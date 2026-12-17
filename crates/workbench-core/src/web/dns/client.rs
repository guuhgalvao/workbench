//! A minimal client: asks a server over UDP (then TCP when truncated), and
//! what Windows resolves (`getaddrinfo`).

use super::*;

pub(super) fn dns_error(message: String) -> Error {
    Error::Service {
        name: "dns".into(),
        message,
    }
}

/// Asks `server` over UDP (the CLI, the doctor and the tests).
pub fn query(server: SocketAddr, name: &str, qtype: u16, timeout: Duration) -> Result<Answer> {
    let id = query_id();
    let msg = encode_query(id, name, qtype).map_err(dns_error)?;
    let any: SocketAddr = if server.is_ipv4() {
        (Ipv4Addr::UNSPECIFIED, 0).into()
    } else {
        (Ipv6Addr::UNSPECIFIED, 0).into()
    };
    let sock = UdpSocket::bind(any).map_err(|e| dns_error(format!("UDP socket: {e}")))?;
    sock.set_read_timeout(Some(timeout))
        .map_err(|e| dns_error(e.to_string()))?;
    sock.send_to(&msg, server)
        .map_err(|e| dns_error(format!("{server}: {e}")))?;
    let mut buf = [0u8; MAX_MESSAGE];
    loop {
        let (n, from) = sock.recv_from(&mut buf).map_err(|e| match e.kind() {
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
                dns_error(format!("{server} did not answer"))
            }
            // Windows reports the ICMP "port unreachable" this way.
            io::ErrorKind::ConnectionReset => {
                dns_error(format!("nothing is listening on {server}"))
            }
            _ => dns_error(format!("{server}: {e}")),
        })?;
        if from != server {
            continue;
        }
        if let Ok(a) = decode_response(&buf[..n], id) {
            return Ok(a);
        }
    }
}

/// Asks `server` over TCP (the length-prefixed form).
pub fn query_tcp(server: SocketAddr, name: &str, qtype: u16, timeout: Duration) -> Result<Answer> {
    let id = query_id();
    let msg = encode_query(id, name, qtype).map_err(dns_error)?;
    let mut s = TcpStream::connect_timeout(&server, timeout)
        .map_err(|e| dns_error(format!("{server}: {e}")))?;
    let io_err = |e: io::Error| dns_error(format!("{server}: {e}"));
    s.set_read_timeout(Some(timeout)).map_err(io_err)?;
    s.set_write_timeout(Some(timeout)).map_err(io_err)?;
    s.write_all(&(msg.len() as u16).to_be_bytes())
        .map_err(io_err)?;
    s.write_all(&msg).map_err(io_err)?;
    let mut len = [0u8; 2];
    s.read_exact(&mut len).map_err(io_err)?;
    let mut buf = vec![0u8; u16::from_be_bytes(len) as usize];
    s.read_exact(&mut buf).map_err(io_err)?;
    decode_response(&buf, id).map_err(dns_error)
}

/// What Windows answers for `name` (`getaddrinfo`, the path of PHP, Node,
/// .NET and the browsers): the addresses, or the error.
pub fn resolve_windows(name: &str) -> std::result::Result<Vec<IpAddr>, String> {
    (name, 0u16)
        .to_socket_addrs()
        .map(|it| {
            let mut v: Vec<IpAddr> = it.map(|a| a.ip()).collect();
            v.sort();
            v.dedup();
            v
        })
        .map_err(|e| e.to_string())
}

/// Whether the addresses are the loopback ones the DNS gives.
pub fn is_loopback_answer(addrs: &[IpAddr]) -> bool {
    !addrs.is_empty() && addrs.iter().all(|a| a.is_loopback())
}

/// Whether the DNS at `addr` answers a local name with `127.0.0.1`.
pub fn responds(addr: SocketAddr) -> bool {
    matches!(
        query(addr, "wb-check.test", TYPE_A, Duration::from_millis(700)),
        Ok(a) if a.rcode == Rcode::NoError && a.addrs == [IpAddr::V4(LOOPBACK_V4)]
    )
}
