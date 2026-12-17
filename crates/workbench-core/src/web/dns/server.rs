//! The responder: UDP and TCP on the loopback, with `SO_EXCLUSIVEADDRUSE`.

use super::*;

const TCP_CONNECTIONS: usize = 16;

const TCP_TIMEOUT: Duration = Duration::from_secs(5);

const TCP_QUERIES: usize = 64;

const UDP_POLL: Duration = Duration::from_millis(250);

// ------------------------------------------------------------------ server

/// The responder: one UDP and one TCP socket on the same address, each
/// with its thread. Stopped by [`Server::stop`] or when dropped.
pub struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Server {
    /// Binds `addr` (UDP first, then TCP on the same port; port 0 picks a
    /// free one, for the tests) and starts answering.
    pub fn start(addr: SocketAddr) -> Result<Server> {
        if !addr.ip().is_loopback() {
            return Err(dns_error(format!(
                "{} is not a loopback address",
                addr.ip()
            )));
        }
        let udp_raw = exclusive_socket(addr, false)?;
        // SAFETY: a socket just created, bound and owned by nothing else.
        let udp = unsafe { UdpSocket::from_raw_socket(udp_raw) };
        let addr = udp.local_addr().map_err(|e| dns_error(e.to_string()))?;
        let tcp_raw = exclusive_socket(addr, true)?;
        // SAFETY: as above, and listening.
        let tcp = unsafe { TcpListener::from_raw_socket(tcp_raw) };
        udp.set_read_timeout(Some(UDP_POLL))
            .map_err(|e| dns_error(e.to_string()))?;

        let stop = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::new();
        let s = stop.clone();
        threads.push(
            std::thread::Builder::new()
                .name("dns-udp".into())
                .spawn(move || serve_udp(&udp, &s))
                .map_err(|e| dns_error(e.to_string()))?,
        );
        let s = stop.clone();
        threads.push(
            std::thread::Builder::new()
                .name("dns-tcp".into())
                .spawn(move || serve_tcp(&tcp, &s))
                .map_err(|e| dns_error(e.to_string()))?,
        );
        Ok(Server {
            addr,
            stop,
            threads,
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Stops both threads and closes the sockets.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if self.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        // Wakes the accept of the TCP thread.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_secs(1));
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn serve_udp(sock: &UdpSocket, stop: &AtomicBool) {
    let mut buf = vec![0u8; MAX_MESSAGE + 1];
    while !stop.load(Ordering::SeqCst) {
        let (n, from) = match sock.recv_from(&mut buf) {
            Ok(r) => r,
            // Timeouts (to look at the flag) and the ICMP errors Windows
            // reports on the next receive after a send to a closed port.
            Err(_) => continue,
        };
        if n > MAX_MESSAGE {
            continue;
        }
        if let Some(resp) = handle(&buf[..n]) {
            let _ = sock.send_to(&resp, from);
        }
    }
}

fn serve_tcp(listener: &TcpListener, stop: &Arc<AtomicBool>) {
    let active = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = conn else { continue };
        if active.fetch_add(1, Ordering::SeqCst) >= TCP_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let counter = active.clone();
        let spawned = std::thread::Builder::new()
            .name("dns-tcp-conn".into())
            .spawn(move || {
                serve_conn(stream);
                counter.fetch_sub(1, Ordering::SeqCst);
            });
        if spawned.is_err() {
            active.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn serve_conn(mut s: TcpStream) {
    if s.set_read_timeout(Some(TCP_TIMEOUT)).is_err()
        || s.set_write_timeout(Some(TCP_TIMEOUT)).is_err()
    {
        return;
    }
    let mut buf = vec![0u8; MAX_MESSAGE];
    for _ in 0..TCP_QUERIES {
        let mut len = [0u8; 2];
        if s.read_exact(&mut len).is_err() {
            return;
        }
        let len = u16::from_be_bytes(len) as usize;
        if len == 0 || len > MAX_MESSAGE {
            return;
        }
        if s.read_exact(&mut buf[..len]).is_err() {
            return;
        }
        let Some(resp) = handle(&buf[..len]) else {
            return;
        };
        if s.write_all(&(resp.len() as u16).to_be_bytes()).is_err() || s.write_all(&resp).is_err() {
            return;
        }
    }
}

// ------------------------------------------------------------------ sockets

fn winsock_init() {
    use windows::Win32::Networking::WinSock::{WSADATA, WSAStartup};
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut data = WSADATA::default();
        // SAFETY: a plain out structure; WinSock counts the calls and is
        // never cleaned up (the standard library does the same).
        unsafe {
            let _ = WSAStartup(0x0202, &mut data);
        }
    });
}

/// The `sockaddr_in`/`sockaddr_in6` of `addr`, in an aligned buffer.
fn sockaddr(addr: &SocketAddr) -> ([u64; 4], i32) {
    use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    let mut b: Vec<u8> = Vec::with_capacity(32);
    match addr {
        SocketAddr::V4(a) => {
            b.extend_from_slice(&AF_INET.0.to_ne_bytes());
            b.extend_from_slice(&a.port().to_be_bytes());
            b.extend_from_slice(&a.ip().octets());
            b.extend_from_slice(&[0u8; 8]);
        }
        SocketAddr::V6(a) => {
            b.extend_from_slice(&AF_INET6.0.to_ne_bytes());
            b.extend_from_slice(&a.port().to_be_bytes());
            b.extend_from_slice(&a.flowinfo().to_be_bytes());
            b.extend_from_slice(&a.ip().octets());
            b.extend_from_slice(&a.scope_id().to_ne_bytes());
        }
    }
    let len = b.len() as i32;
    b.resize(32, 0);
    let mut out = [0u64; 4];
    for (i, chunk) in b.as_chunks::<8>().0.iter().enumerate() {
        out[i] = u64::from_ne_bytes(*chunk);
    }
    (out, len)
}

/// A UDP (or listening TCP) socket bound to `addr` with
/// `SO_EXCLUSIVEADDRUSE`. A busy address becomes [`Error::PortBusy`] with
/// the processes on that port.
fn exclusive_socket(addr: SocketAddr, tcp: bool) -> Result<RawSocket> {
    use windows::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, IPPROTO_TCP, IPPROTO_UDP, SO_EXCLUSIVEADDRUSE, SOCK_DGRAM, SOCK_STREAM,
        SOCKADDR, SOL_SOCKET, WSAGetLastError, bind, closesocket, listen, setsockopt, socket,
    };
    winsock_init();
    let af = if addr.is_ipv4() {
        AF_INET.0
    } else {
        AF_INET6.0
    } as i32;
    let (ty, proto) = if tcp {
        (SOCK_STREAM, IPPROTO_TCP.0)
    } else {
        (SOCK_DGRAM, IPPROTO_UDP.0)
    };
    let what = if tcp { "TCP" } else { "UDP" };
    // SAFETY: a new socket, configured, bound and either returned to the
    // caller (who owns it) or closed here on error; the sockaddr buffer
    // outlives the call.
    unsafe {
        let s = socket(af, ty, proto).map_err(|e| Error::win32("socket", e))?;
        // Not inherited: the tray starts Nginx and php-cgi after the DNS,
        // and a child holding the socket would keep the address taken after
        // the DNS stops (the standard library does the same for its own).
        if let Err(e) = windows::Win32::Foundation::SetHandleInformation(
            windows::Win32::Foundation::HANDLE(s.0 as *mut std::ffi::c_void),
            windows::Win32::Foundation::HANDLE_FLAG_INHERIT.0,
            windows::Win32::Foundation::HANDLE_FLAGS(0),
        ) {
            let _ = closesocket(s);
            return Err(Error::win32("SetHandleInformation", e));
        }
        let fail = |op: &str| -> Error {
            let code = WSAGetLastError().0;
            let _ = closesocket(s);
            // WSAEADDRINUSE, or WSAEACCES for an exclusive socket of
            // another process.
            if code == 10048 || code == 10013 {
                return Error::PortBusy {
                    port: addr.port(),
                    owner: owners_text(addr),
                };
            }
            dns_error(format!(
                "{what} {op} {addr}: {}",
                io::Error::from_raw_os_error(code)
            ))
        };
        let one = 1i32.to_ne_bytes();
        if setsockopt(s, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, Some(&one)) != 0 {
            return Err(fail("setsockopt"));
        }
        let (buf, len) = sockaddr(&addr);
        if bind(s, buf.as_ptr().cast::<SOCKADDR>(), len) != 0 {
            return Err(fail("bind"));
        }
        if tcp && listen(s, 128) != 0 {
            return Err(fail("listen"));
        }
        Ok(s.0 as RawSocket)
    }
}
