//! Loopback integration tests for `ee_net::net::tokio_host::TokioHost` (docs/progress/c2-tokio-plan.md C2.2).
//!
//! Covers:
//! - TCP listen / accept / connect / send / recv / peek / close with `ee_base::ts::safe` event signalling
//! - UDP datagram send_to / recv_from with async readability event re-arming
//! - UDP LAN query (`collect_datagrams`) with a real-time `tokio::time` window (no busy poll)
//! - Full `ee_net_tcp::plugin::Tcp<TokioHost>` publish + UDP game channel + TCP xfer channel loopback

#![forbid(unsafe_code)]

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ee_base::ts::safe::{event_clear, event_free, event_new, event_wait};
use ee_net::net::tokio_host::TokioHost;
use ee_net::runtime::NetRuntime;
use ee_net_tcp::host::{
    net16, Host, SockAddr, EVENT_ACCEPT, EVENT_READ, E_WOULD_BLOCK, MAX_BACKLOG, SOCK_DGRAM, SOCK_INVALID, SOCK_STREAM,
};
use ee_net_tcp::plugin::{Tcp, NATIVE_ERROR, OK, WOULD_BLOCK};

fn loopback_addr(port_host: u16) -> SockAddr {
    SockAddr::new(net16(port_host), u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets()))
}

// Readiness is advisory. A nonblocking peek or recv can still report E_WOULD_BLOCK,
// which rearms the watcher. Require a fresh event for each retry within the original timeout.
fn wait_for_tcp_read(host: &TokioHost, event: usize, reason: &str, mut read: impl FnMut() -> i32) -> i32 {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for {reason}");
        assert_eq!(event_wait(event, remaining.as_millis().max(1) as u32), 0, "read_ev should fire on {reason}");
        event_clear(event);
        let n = read();
        if n != -1 {
            return n;
        }
        assert_eq!(host.last_error(), E_WOULD_BLOCK, "unexpected socket error on {reason}");
    }
}

#[test]
fn tcp_listen_accept_connect_send_recv_close_with_events() {
    let rt = NetRuntime::new().expect("NetRuntime::new");
    let host = TokioHost::new(rt.net_handle());
    assert!(host.startup());

    let accept_ev = event_new(true);
    let read_ev = event_new(true);
    assert_ne!(accept_ev, 0);
    assert_ne!(read_ev, 0);

    // 1. Bind & listen on 127.0.0.1:0
    let listener = host.open(SOCK_STREAM);
    assert_ne!(listener, SOCK_INVALID);
    assert!(host.set_non_blocking(listener, true));
    assert!(host.bind(listener, &loopback_addr(0)));
    let mut bound = SockAddr::default();
    assert!(host.get_name(listener, &mut bound));
    assert_ne!(bound.port, 0);
    assert!(host.listen(listener, MAX_BACKLOG));
    assert!(host.select_event(listener, accept_ev, EVENT_ACCEPT));

    // No connection yet -> E_WOULD_BLOCK
    assert_eq!(host.accept(listener, None), SOCK_INVALID);
    assert_eq!(host.last_error(), E_WOULD_BLOCK);

    // 2. Client connects -> accept_ev fires from tokio accept loop
    let client = host.open(SOCK_STREAM);
    assert_ne!(client, SOCK_INVALID);
    assert!(host.connect(client, &bound));

    assert_eq!(event_wait(accept_ev, 2_000), 0, "accept_ev should fire on incoming TCP connection");
    event_clear(accept_ev);

    let mut peer = SockAddr::default();
    let server_conn = host.accept(listener, Some(&mut peer));
    assert_ne!(server_conn, SOCK_INVALID);
    assert_eq!(peer.address, u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets()));
    assert_ne!(peer.port, 0);

    // 3. Register readability event on accepted connection
    assert!(host.select_event(server_conn, read_ev, EVENT_READ));
    let mut buf = [0u8; 64];
    assert_eq!(host.recv(server_conn, &mut buf), -1);
    assert_eq!(host.last_error(), E_WOULD_BLOCK);

    // Peek on open idle stream -> E_WOULD_BLOCK (is_alive == true)
    let mut peek_byte = [0u8; 1];
    assert_eq!(host.peek(server_conn, &mut peek_byte), -1);
    assert_eq!(host.last_error(), E_WOULD_BLOCK);

    // 4. Client -> Server send/recv with event notification and peek
    let msg = b"hello tokio lockstep";
    assert_eq!(host.send(client, msg), msg.len() as i32);
    let peeked = wait_for_tcp_read(&host, read_ev, "incoming TCP data", || host.peek(server_conn, &mut peek_byte));
    assert_eq!(peeked, 1);
    assert_eq!(peek_byte[0], b'h');

    let n = host.recv(server_conn, &mut buf);
    assert_eq!(n, msg.len() as i32);
    assert_eq!(&buf[..n as usize], msg);

    // 5. Server -> Client reply
    let reply = b"ack from server";
    assert_eq!(host.send(server_conn, reply), reply.len() as i32);
    let n = host.recv(client, &mut buf);
    assert_eq!(n, reply.len() as i32);
    assert_eq!(&buf[..n as usize], reply);

    // 6. Client closes -> server observes EOF (0)
    assert!(host.close(client));
    let eof = wait_for_tcp_read(&host, read_ev, "peer EOF", || host.recv(server_conn, &mut buf));
    assert_eq!(eof, 0);

    assert!(host.close(server_conn));
    assert!(host.close(listener));
    assert!(host.cleanup());

    event_free(read_ev);
    event_free(accept_ev);
}

#[test]
fn udp_datagram_exchange_and_readiness_event_rearm() {
    let rt = NetRuntime::new().expect("NetRuntime::new");
    let host = TokioHost::new(rt.net_handle());

    let rx_ev = event_new(true);
    assert_ne!(rx_ev, 0);

    let rx = host.open(SOCK_DGRAM);
    let tx = host.open(SOCK_DGRAM);
    assert!(host.bind(rx, &loopback_addr(0)));
    assert!(host.bind(tx, &loopback_addr(0)));

    let mut rx_addr = SockAddr::default();
    let mut tx_addr = SockAddr::default();
    assert!(host.get_name(rx, &mut rx_addr));
    assert!(host.get_name(tx, &mut tx_addr));

    assert!(host.select_event(rx, rx_ev, EVENT_READ));

    // Empty initially -> E_WOULD_BLOCK
    let mut buf = [0u8; 64];
    let mut from = SockAddr::default();
    assert_eq!(host.recv_from(rx, &mut buf, &mut from), -1);
    assert_eq!(host.last_error(), E_WOULD_BLOCK);

    // Send a burst of 3 datagrams, drain all 3 until E_WOULD_BLOCK
    for i in 0..3u8 {
        let payload = [b'p', b'k', b't', b'0' + i];
        assert_eq!(host.send_to(tx, &payload, &rx_addr), payload.len() as i32);
    }

    let mut got = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(2);
    while got.len() < 3 && Instant::now() < deadline {
        assert_eq!(event_wait(rx_ev, 2_000), 0);
        event_clear(rx_ev);
        loop {
            let n = host.recv_from(rx, &mut buf, &mut from);
            if n > 0 {
                assert_eq!(from.address, tx_addr.address);
                assert_eq!(from.port, tx_addr.port);
                got.push(buf[..n as usize].to_vec());
            } else {
                assert_eq!(host.last_error(), E_WOULD_BLOCK);
                break;
            }
        }
    }
    assert_eq!(got, vec![b"pkt0".to_vec(), b"pkt1".to_vec(), b"pkt2".to_vec()]);

    // Send a 4th datagram AFTER draining to prove the tokio readability watcher re-armed cleanly.
    assert_eq!(host.send_to(tx, b"after-drain", &rx_addr), 11);
    let mut after_drain = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while after_drain.is_none() && Instant::now() < deadline {
        assert_eq!(event_wait(rx_ev, 2_000), 0, "rx_ev must re-arm after E_WOULD_BLOCK drain");
        event_clear(rx_ev);
        let n = host.recv_from(rx, &mut buf, &mut from);
        if n > 0 {
            after_drain = Some(buf[..n as usize].to_vec());
        } else {
            assert_eq!(host.last_error(), E_WOULD_BLOCK);
        }
    }
    assert_eq!(after_drain.as_deref(), Some(b"after-drain".as_slice()));

    assert!(host.close(tx));
    assert!(host.close(rx));
    event_free(rx_ev);
}

#[test]
fn udp_lan_query_collect_datagrams_real_time_window() {
    let rt = NetRuntime::new().expect("NetRuntime::new");
    let handle = rt.net_handle();
    let host = TokioHost::new(handle.clone());

    let rx = host.open(SOCK_DGRAM);
    assert!(host.bind(rx, &loopback_addr(0)));
    let mut rx_addr = SockAddr::default();
    assert!(host.get_name(rx, &mut rx_addr));
    let rx_port = u16::from_be(rx_addr.port);

    // The responder's two datagrams are sent (and waited for) before the window opens: sent during the 120 ms window
    // from a tokio task, a loaded machine could schedule the task too late for them to land in it (the test failed
    // about one run in five that way). The window still has to wait its whole length and hand over both.
    let responder = handle.spawn(async move {
        let sock = tokio::net::UdpSocket::bind("127.0.0.1:0").await.expect("bind responder");
        let target = format!("127.0.0.1:{rx_port}");
        sock.send_to(b"announce-1", &target).await.expect("send 1");
        sock.send_to(b"announce-2", &target).await.expect("send 2");
    });
    handle.block_on(responder).expect("responder task");

    let start = Instant::now();
    let mut collected = Vec::new();
    host.collect_datagrams(rx, 120, &mut |pkt, from| {
        assert_eq!(from.address, u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets()));
        collected.push(pkt.to_vec());
    });
    let elapsed = start.elapsed();

    assert_eq!(collected, vec![b"announce-1".to_vec(), b"announce-2".to_vec()]);
    assert!(
        elapsed >= Duration::from_millis(100) && elapsed < Duration::from_millis(1_500),
        "collect_datagrams(120 ms) real-time window took {elapsed:?}"
    );
    assert!(host.close(rx));
}

#[test]
fn tcp_plugin_lockstep_and_xfer_loopback() {
    let rt = NetRuntime::new().expect("NetRuntime::new");
    let data_ev = event_new(true);
    let listen_ev = event_new(true);
    let accept_ev = event_new(true);
    let client_ev = event_new(true);
    let xfer_ev = event_new(true);

    // 1. Publish server (xfer=true -> UDP game port + TCP xfer listen port, flag55=true skips LAN broadcast)
    // Both peers need the same offset for the adjacent UDP/TCP ports. The old fixed pair 50434/50435
    // is in Windows' ephemeral range. Spread attempts below that range and let publish bind the pair
    // directly so another process cannot claim it between a probe and the real bind.
    const WSAEACCES: u32 = 10013; // Windows can reserve an entire port range.
    const WSAEADDRINUSE: u32 = 10048;
    let mut attempt = 0;
    let (server_tcp, mut server, port_offset) = loop {
        let offset = 1 + ((std::process::id() % 14000 + attempt * 509) % 14000) as i32;
        let tcp = Arc::new(Tcp::new(TokioHost::with_port_offset(rt.net_handle(), offset)));
        assert_eq!(tcp.activate(), OK);
        let mut server = None;
        let r = tcp.publish(
            b"EEService",
            b"TestHost",
            false,
            true,
            data_ev,
            listen_ev,
            accept_ev,
            &mut server,
            true,
            false,
            0,
        );
        let error = tcp.host.last_error();
        if r == NATIVE_ERROR && matches!(error, WSAEADDRINUSE | WSAEACCES) && attempt < 15 {
            // The host owns any UDP socket opened before a failed TCP bind. Drop it with this attempt.
            assert_eq!(tcp.deactivate(), OK);
            attempt += 1;
            continue;
        }
        assert_eq!(r, OK, "publish failed at port offset {offset}, socket error {error}");
        break (tcp, server.expect("published server"), offset);
    };
    let client_tcp = Arc::new(Tcp::new(TokioHost::with_port_offset(rt.net_handle(), port_offset)));
    assert_eq!(client_tcp.activate(), OK);

    // 2. Client connects over UDP game channel (kind = 2) to 127.0.0.1
    let mut client_conn = None;
    let r = client_tcp.connect(b"127.0.0.1", b"", b"", 2, client_ev, 0, &mut client_conn);
    assert_eq!(r, OK, "client UDP connect should succeed");
    let client_conn = client_conn.expect("client connection");

    // 3. Client sends initial handshake packet (byte[1] == 0x22 registers the client slot on the server)
    let mut hello = vec![0u8, 0x22, 0x01, 0x02, 0x03, 0x04];
    assert_eq!(client_tcp.send(&client_conn, &mut hello), OK);

    assert_eq!(event_wait(data_ev, 2_000), 0, "server data_ev should fire on client UDP packet");
    event_clear(data_ev);

    let mut recv_buf = [0u8; 0x200];
    let mut received = 0u32;
    let mut client_index = u32::MAX;
    assert_eq!(server_tcp.receive_from(&mut server, &mut recv_buf, &mut received, &mut client_index), OK);
    assert_eq!(client_index, 0);
    assert_eq!(received, 6);
    assert_eq!(&recv_buf[1..6], &[0x22, 0x01, 0x02, 0x03, 0x04]);

    // 4. Server replies to client slot 0 over UDP
    let mut tick_pkt = vec![0u8, 0x77, 0xAA, 0xBB, 0xCC];
    assert_eq!(server_tcp.send_to(&server, 0, &mut tick_pkt), OK);

    assert_eq!(event_wait(client_ev, 2_000), 0, "client_ev should fire on server UDP reply");
    event_clear(client_ev);
    assert_eq!(client_tcp.receive(&client_conn, &mut recv_buf, &mut received), OK);
    assert_eq!(received, 5);
    assert_eq!(&recv_buf[1..5], &[0x77, 0xAA, 0xBB, 0xCC]);

    // No more packets -> WOULD_BLOCK
    assert_eq!(client_tcp.receive(&client_conn, &mut recv_buf, &mut received), WOULD_BLOCK);

    // 5. Client opens TCP xfer connection; server accepts and sends xfer payload
    let mut xfer_conn = None;
    assert_eq!(client_tcp.connect_for_xfer(Some(&client_conn), 1, xfer_ev, &mut xfer_conn), OK);
    let xfer_conn = xfer_conn.expect("xfer connection");

    assert_eq!(event_wait(accept_ev, 2_000), 0, "server accept_ev should fire on client xfer TCP connect");
    event_clear(accept_ev);
    let mut accepted_xfer = None;
    assert_eq!(server_tcp.accept_for_xfer(&mut server, &mut accepted_xfer), OK);
    assert!(accepted_xfer.is_some());

    let xfer_payload = b"scenario-transfer-chunk";
    assert_eq!(server_tcp.xfer_send_to(&server, 0, xfer_payload), OK);
    assert_eq!(event_wait(xfer_ev, 2_000), 0, "client xfer_ev should fire on TCP xfer data");
    event_clear(xfer_ev);
    assert_eq!(client_tcp.xfer_receive(&mut recv_buf, &mut received), OK);
    assert_eq!(&recv_buf[..received as usize], xfer_payload);

    // 6. Clean teardown
    let mut xfer_slot = Some(xfer_conn);
    let _ = client_tcp.close_connection(&mut xfer_slot);
    let mut client_slot = Some(client_conn);
    let _ = client_tcp.close_connection(&mut client_slot);
    let mut server_slot = Some(server);
    assert_eq!(server_tcp.close_server(&mut server_slot), OK);
    assert_eq!(client_tcp.deactivate(), OK);
    assert_eq!(server_tcp.deactivate(), OK);

    event_free(xfer_ev);
    event_free(client_ev);
    event_free(accept_ev);
    event_free(listen_ev);
    event_free(data_ev);
}
