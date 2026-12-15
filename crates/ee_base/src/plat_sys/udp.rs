//! UDP sockets as the game wants them on every system: an ICMP port-unreachable is no error.
//!
//! Windows reports one (the reply to an earlier datagram sent to a port nobody listens on) as WSAECONNRESET on the
//! UDP socket's next receive, so a stale reply reads as an error while real datagrams are still to come. POSIX never
//! reports it on an unconnected socket. Every UDP socket the game makes (tokio's, in `ee_net` and `ee_won_net`) goes
//! through [`ignore_port_unreachable`] before it is used.

use std::io;

/// Turns `SIO_UDP_CONNRESET` off on Windows (nothing to do elsewhere).
#[cfg(windows)]
pub fn ignore_port_unreachable(socket: &impl std::os::windows::io::AsSocket) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    use std::ptr::null_mut;
    use windows_sys::Win32::Networking::WinSock::{WSAGetLastError, WSAIoctl, SIO_UDP_CONNRESET, SOCKET, SOCKET_ERROR};
    let report: u32 = 0; // FALSE
    let input: *const u32 = &report;
    let mut returned = 0u32;
    let raw = socket.as_socket().as_raw_socket() as SOCKET;
    // SAFETY: a live socket (borrowed for the call); a 4-byte BOOL in, no out buffer, no overlapped, no routine; the
    // error read on the same thread right after
    let error = unsafe {
        let r = WSAIoctl(raw, SIO_UDP_CONNRESET, input.cast(), 4, null_mut(), 0, &mut returned, null_mut(), None);
        (r == SOCKET_ERROR).then(|| WSAGetLastError())
    };
    error.map_or(Ok(()), |code| Err(io::Error::from_raw_os_error(code)))
}

/// Turns `SIO_UDP_CONNRESET` off on Windows (nothing to do elsewhere).
#[cfg(unix)]
pub fn ignore_port_unreachable(_socket: &impl std::os::fd::AsFd) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::ignore_port_unreachable;
    use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
    use std::time::Duration;

    /// A datagram sent to a port nobody listens on, then one received: the socket made by `ignore_port_unreachable`
    /// reads the second datagram (on Windows a plain one reads the ICMP port-unreachable as WSAECONNRESET first).
    #[test]
    fn a_udp_socket_survives_a_send_to_a_closed_port() {
        let loopback = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        let closed = {
            let gone = UdpSocket::bind(loopback).unwrap();
            gone.local_addr().unwrap()
        };
        let peer = UdpSocket::bind(loopback).unwrap();
        let receive_after_a_closed_port = |socket: &UdpSocket| {
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            socket.send_to(b"nobody", closed).unwrap();
            std::thread::sleep(Duration::from_millis(50)); // the ICMP reply's time to come back
            peer.send_to(b"hello", socket.local_addr().unwrap()).unwrap();
            let mut buffer = [0u8; 16];
            socket.recv_from(&mut buffer).map(|(n, from)| (buffer[..n].to_vec(), from))
        };
        let socket = UdpSocket::bind(loopback).unwrap();
        ignore_port_unreachable(&socket).unwrap();
        let (data, from) = receive_after_a_closed_port(&socket).unwrap();
        assert_eq!((data.as_slice(), from), (&b"hello"[..], peer.local_addr().unwrap()));
        // the same exchange without it: Windows reports the closed port on the next receive
        #[cfg(windows)]
        {
            let plain = UdpSocket::bind(loopback).unwrap();
            let error = receive_after_a_closed_port(&plain).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::ConnectionReset);
        }
    }
}
