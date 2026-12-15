//! C2.4 GameSpy UDP loopback integration test (docs/progress/c2-tokio-plan.md C2.4):
//! verifies GameSpy over `tokio::net::UdpSocket` with the real-time clock — heartbeat out to a loopback master
//! socket, query + `\secure\` challenge answered on loopback, and clean shutdown.

#![forbid(unsafe_code)]

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::Duration;

use ee_won_net::gamespy::{
    self, gs_encode, gs_encrypt, qr_init, qr_process_queries, qr_send_statechanged, qr_shutdown, set_master_host,
    set_master_port, QueryCallback,
};
use ee_won_net::runtime;
use tokio::net::UdpSocket;

#[test]
fn gamespy_tokio_udp_heartbeat_and_query_loopback() {
    let master = runtime::block_on(UdpSocket::bind(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))))
        .expect("bind loopback master");
    let master_port = master.local_addr().expect("master local_addr").port();
    set_master_host(b"127.0.0.1");
    set_master_port(master_port);

    let secret_key = b"s3cr3tKEY";
    let cb: QueryCallback = Arc::new(|kind| match kind {
        0 => b"\\gamename\\ee_aoc\\gamever\\2.0".to_vec(),
        1 => b"\\hostname\\TokioLAN\\mapname\\Continental".to_vec(),
        2 => b"\\timelimit\\0".to_vec(),
        3 => b"\\player_0\\Host".to_vec(),
        _ => Vec::new(),
    });

    let (code, qr) = qr_init(true, Some(b"127.0.0.1"), 0, b"ee_aoc", secret_key, cb);
    assert_eq!(code, 0, "qr_init failed with {code}");
    let qr = qr.expect("QrHandle");
    let qport = qr.rec().qport as u16;
    assert_ne!(qport, 0);

    // 1. First pump emits the initial heartbeat to our loopback master on real-time clock.
    // Prime the monotonic epoch and advance > 0 ms (GameSpy treats `lastheartbeat == 0` as "never sent").
    let _ = gamespy::current_time();
    std::thread::sleep(Duration::from_millis(5));
    let before = gamespy::current_time();
    qr_process_queries(Some(&qr));
    let mut buf = [0u8; 2048];
    let (n, _) =
        runtime::block_on(async { tokio::time::timeout(Duration::from_secs(2), master.recv_from(&mut buf)).await })
            .expect("heartbeat timeout")
            .expect("master recv_from");
    let hb = std::str::from_utf8(&buf[..n]).expect("utf8 heartbeat");
    assert_eq!(hb, format!("\\heartbeat\\{qport}\\gamename\\ee_aoc"));
    assert!(qr.rec().lastheartbeat.wrapping_sub(before) < 2_000);

    // 2. Client sends a \basic\\info\\secure\ query over loopback UDP and receives the signed reply.
    let client = runtime::block_on(UdpSocket::bind(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))))
        .expect("bind loopback client");
    // a client as the game makes its UDP sockets: on Windows a query to the shut-down port would otherwise come back
    // as an ICMP port-unreachable reported on this socket's next receive (WSAECONNRESET), not as silence
    ee_base::plat_sys::udp::ignore_port_unreachable(&client).expect("client ignores port-unreachable");
    let query_target = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, qport));
    runtime::block_on(client.send_to(b"\\basic\\\\info\\\\secure\\abcdef\\", query_target)).expect("send query");
    std::thread::sleep(Duration::from_millis(20));

    qr_process_queries(Some(&qr));
    let (n, _) =
        runtime::block_on(async { tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut buf)).await })
            .expect("query reply timeout")
            .expect("client recv_from");
    let reply = std::str::from_utf8(&buf[..n]).expect("utf8 reply");

    let mut challenge = b"abcdef".to_vec();
    gs_encrypt(secret_key, &mut challenge);
    let expected_validate = String::from_utf8(gs_encode(&challenge)).expect("utf8 validate");
    assert!(reply.contains("\\gamename\\ee_aoc\\gamever\\2.0"), "reply={reply}");
    assert!(reply.contains("\\hostname\\TokioLAN\\mapname\\Continental"), "reply={reply}");
    assert!(reply.contains(&format!("\\validate\\{expected_validate}")), "reply={reply}");
    assert!(reply.contains("\\final\\\\queryid\\2.1"), "reply={reply}");

    // 3. State-changed heartbeat reaches master.
    qr_send_statechanged(Some(&qr));
    let (n, _) =
        runtime::block_on(async { tokio::time::timeout(Duration::from_secs(2), master.recv_from(&mut buf)).await })
            .expect("statechanged timeout")
            .expect("master recv_from");
    assert_eq!(
        std::str::from_utf8(&buf[..n]).expect("utf8"),
        format!("\\heartbeat\\{qport}\\gamename\\ee_aoc\\statechanged\\")
    );

    // 4. Shutdown closes the socket; subsequent queries are ignored.
    qr_shutdown(Some(&qr));
    runtime::block_on(client.send_to(b"\\basic\\", query_target)).expect("send after shutdown");
    std::thread::sleep(Duration::from_millis(20));
    qr_process_queries(Some(&qr));
    let after =
        runtime::block_on(async { tokio::time::timeout(Duration::from_millis(100), client.recv_from(&mut buf)).await });
    assert!(after.is_err(), "expected no reply after qr_shutdown");
}
