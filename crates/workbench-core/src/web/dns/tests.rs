use super::*;
use crate::testing::TestKey;

fn q(name: &str, qtype: u16) -> Vec<u8> {
    encode_query(0x1234, name, qtype).unwrap()
}

fn answer(msg: &[u8]) -> Answer {
    decode_response(&handle(msg).expect("an answer"), 0x1234).unwrap()
}

fn rcode_of(resp: &[u8]) -> u8 {
    resp[3] & 0x0F
}

#[test]
fn local_names_get_loopback() {
    for name in [
        "acme-shop.test",
        "tenant.acme-shop.test",
        "a.b.c.app.test.",
        "ACME-Shop.TEST",
        "test",
        "app.localhost",
        "tenant.app.localhost",
        "localhost",
    ] {
        let a = answer(&q(name, TYPE_A));
        assert_eq!(a.rcode, Rcode::NoError, "{name}");
        assert!(a.authoritative, "{name}");
        assert_eq!(a.addrs, [IpAddr::V4(LOOPBACK_V4)], "{name}");
        let a = answer(&q(name, TYPE_AAAA));
        assert_eq!(a.addrs, [IpAddr::V6(LOOPBACK_V6)], "{name}");
    }
    let a = answer(&q("app.test", TYPE_ANY));
    assert_eq!(a.addrs, [IpAddr::V4(LOOPBACK_V4), IpAddr::V6(LOOPBACK_V6)]);
}

#[test]
fn the_answer_echoes_the_question() {
    let msg = q("Tenant.App.Test", TYPE_A);
    let resp = handle(&msg).unwrap();
    assert_eq!(&resp[..2], &[0x12, 0x34]);
    // QR, AA and RD set; RA not (it never recurses).
    assert_eq!(resp[2], 0x80 | 0x04 | 0x01);
    assert_eq!(resp[3] & 0x80, 0);
    // The question, byte for byte (the case of the name included).
    assert_eq!(&resp[12..msg.len()], &msg[12..]);
    // One answer, pointing to the question, with the TTL.
    assert_eq!(&resp[6..8], &[0, 1]);
    let rr = &resp[msg.len()..];
    assert_eq!(&rr[..2], &[0xC0, 0x0C]);
    assert_eq!(u32::from_be_bytes([rr[6], rr[7], rr[8], rr[9]]), TTL);
}

#[test]
fn other_types_get_no_data() {
    // HTTPS (65), MX, TXT, SOA: the name exists, nothing of that type.
    for t in [65u16, 15, 16, 6, 33] {
        let a = answer(&q("app.test", t));
        assert_eq!(a.rcode, Rcode::NoError, "type {t}");
        assert!(a.addrs.is_empty());
    }
    // No zone transfers.
    for t in [251u16, 252] {
        assert_eq!(answer(&q("app.test", t)).rcode, Rcode::Refused);
    }
}

#[test]
fn other_names_are_refused_never_forwarded() {
    for name in [
        "example.com",
        "test.example.com",
        "localhost.example.com",
        "app.testing",
        "app.local",
        "xtest",
        "",
    ] {
        let a = answer(&q(name, TYPE_A));
        assert_eq!(a.rcode, Rcode::Refused, "{name:?}");
        assert!(!a.authoritative);
        assert!(a.addrs.is_empty());
    }
    // A label "a.test" (with a dot inside it) is not the zone `test`.
    let mut msg = q("x", TYPE_A);
    msg.truncate(12);
    msg.extend_from_slice(&[6, b'a', b'.', b't', b'e', b's', b't', 0, 0, 1, 0, 1]);
    assert_eq!(answer(&msg).rcode, Rcode::Refused);
}

#[test]
fn other_classes_are_refused() {
    let mut msg = q("app.test", TYPE_A);
    let n = msg.len();
    msg[n - 1] = 3; // CH
    assert_eq!(answer(&msg).rcode, Rcode::Refused);
}

#[test]
fn malformed_queries() {
    // Shorter than a header, longer than the limit, or a response: silence.
    assert!(handle(&[]).is_none());
    assert!(handle(&[0u8; 11]).is_none());
    let mut long = q("app.test", TYPE_A);
    long.resize(MAX_MESSAGE + 1, 0);
    assert!(handle(&long).is_none());
    let mut resp = q("app.test", TYPE_A);
    resp[2] |= 0x80;
    assert!(handle(&resp).is_none());

    let formerr = |msg: &[u8]| {
        let r = handle(msg).expect("FORMERR");
        assert_eq!(rcode_of(&r), 1, "{msg:?}");
        assert_eq!(&r[4..6], &[0, 0]);
    };
    // Counts: no question, two questions, answers or authority records,
    // more than one additional record.
    for (i, v) in [(5usize, 0u8), (5, 2), (7, 1), (9, 1), (11, 2)] {
        let mut m = q("app.test", TYPE_A);
        m[i] = v;
        formerr(&m);
    }
    // Cut inside the name, and cut before the type.
    let m = q("app.test", TYPE_A);
    formerr(&m[..16]);
    formerr(&m[..m.len() - 2]);
    // A compression pointer, and a reserved label type, in the question.
    let mut m = m[..12].to_vec();
    m.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1]);
    formerr(&m);
    let mut m2 = m[..12].to_vec();
    m2.extend_from_slice(&[0x41, b'a', 0, 0, 1, 0, 1]);
    formerr(&m2);
    // A label longer than 63 cannot be written (the top bits are set).
    let mut m3 = m[..12].to_vec();
    m3.push(64);
    m3.extend_from_slice(&[b'a'; 64]);
    m3.extend_from_slice(&[4, b't', b'e', b's', b't', 0, 0, 1, 0, 1]);
    formerr(&m3);
    // A name longer than 255 bytes.
    let mut m4 = m[..12].to_vec();
    for _ in 0..5 {
        m4.push(63);
        m4.extend_from_slice(&[b'a'; 63]);
    }
    m4.extend_from_slice(&[4, b't', b'e', b's', b't', 0, 0, 1, 0, 1]);
    formerr(&m4);
}

#[test]
fn edns_and_opcodes() {
    // An OPT record after the question is accepted (and ignored).
    let mut m = q("app.test", TYPE_A);
    m[11] = 1;
    m.extend_from_slice(&[0, 0, 41, 0x10, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(answer(&m).addrs, [IpAddr::V4(LOOPBACK_V4)]);
    // Any opcode but QUERY: NOTIMP, keeping the opcode.
    let mut m = q("app.test", TYPE_A);
    m[2] |= 5 << 3; // UPDATE
    let r = handle(&m).unwrap();
    assert_eq!(rcode_of(&r), 4);
    assert_eq!((r[2] >> 3) & 0x0F, 5);
}

#[test]
fn zone_names() {
    assert!(in_zone("app.test"));
    assert!(in_zone("Tenant.App.Localhost."));
    assert!(in_zone("test"));
    assert!(!in_zone("app.testing"));
    assert!(!in_zone("example.com"));
    assert!(!in_zone(""));
    assert!(encode_query(1, "a..test", TYPE_A).is_err());
    assert!(encode_query(1, &format!("{}.test", "a".repeat(64)), TYPE_A).is_err());
}

#[test]
fn decode_checks_the_id_and_the_flag() {
    let resp = handle(&q("app.test", TYPE_A)).unwrap();
    assert!(decode_response(&resp, 0x9999).is_err());
    assert!(decode_response(&q("app.test", TYPE_A), 0x1234).is_err());
    assert!(decode_response(&resp[..resp.len() - 2], 0x1234).is_err());
}

fn local_server() -> Server {
    Server::start("127.0.0.1:0".parse().unwrap()).expect("start the DNS on a high port")
}

#[test]
fn server_answers_udp_and_tcp() {
    let s = local_server();
    let addr = s.addr();
    assert!(addr.port() >= 1024);
    let t = Duration::from_secs(2);
    let a = query(addr, "tenant.app.test", TYPE_A, t).unwrap();
    assert_eq!(a.addrs, [IpAddr::V4(LOOPBACK_V4)]);
    let a = query(addr, "app.localhost", TYPE_AAAA, t).unwrap();
    assert_eq!(a.addrs, [IpAddr::V6(LOOPBACK_V6)]);
    assert_eq!(
        query(addr, "example.com", TYPE_A, t).unwrap().rcode,
        Rcode::Refused
    );
    let a = query_tcp(addr, "tenant.app.test", TYPE_A, t).unwrap();
    assert_eq!(a.addrs, [IpAddr::V4(LOOPBACK_V4)]);
    assert!(responds(addr));

    // Garbage over UDP gets no answer, and the server keeps going.
    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    sock.send_to(&[1, 2, 3], addr).unwrap();
    sock.send_to(&vec![0u8; MAX_MESSAGE + 100], addr).unwrap();
    assert!(responds(addr));

    // Over TCP: a zero length closes the connection; a second query on
    // the same connection works.
    let mut c = TcpStream::connect(addr).unwrap();
    c.set_read_timeout(Some(t)).unwrap();
    for _ in 0..2 {
        let m = q("x.test", TYPE_A);
        c.write_all(&(m.len() as u16).to_be_bytes()).unwrap();
        c.write_all(&m).unwrap();
        let mut len = [0u8; 2];
        c.read_exact(&mut len).unwrap();
        let mut buf = vec![0u8; u16::from_be_bytes(len) as usize];
        c.read_exact(&mut buf).unwrap();
        assert_eq!(decode_response(&buf, 0x1234).unwrap().addrs.len(), 1);
    }
    c.write_all(&[0, 0]).unwrap();
    let mut one = [0u8; 1];
    assert_eq!(c.read(&mut one).unwrap_or(0), 0);

    s.stop();
    assert!(!responds(addr));
}

#[test]
fn restarts_right_away_on_the_same_address() {
    // Turning the DNS off and on again (the tray's "Desligar"/"Ligar") must
    // not wait for the TIME_WAIT of TCP connections the server closed.
    let s = local_server();
    let addr = s.addr();
    for _ in 0..3 {
        // A zero length: the server closes the connection first.
        let mut c = TcpStream::connect(addr).unwrap();
        c.write_all(&[0, 0]).unwrap();
        let mut one = [0u8; 1];
        c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let _ = c.read(&mut one);
    }
    assert!(query_tcp(addr, "a.test", TYPE_A, Duration::from_secs(2)).is_ok());
    for _ in 0..3 {
        drop(connect(&addr));
    }
    s.stop();
    let again = Server::start(addr).expect("started again right away");
    assert!(responds(again.addr()));
    again.stop();
    let third = Server::start(addr).expect("and once more");
    assert_eq!(third.addr(), addr);
}

#[test]
fn child_processes_do_not_keep_the_sockets() {
    // The tray starts Nginx and php-cgi after the DNS: they must not inherit
    // its sockets, or the address stays taken after the DNS stops.
    let s = local_server();
    let addr = s.addr();
    let mut child = std::process::Command::new("cmd.exe")
        .args(["/c", "ping -n 6 127.0.0.1 >nul"])
        .spawn()
        .unwrap();
    s.stop();
    let again = Server::start(addr);
    let _ = child.kill();
    let _ = child.wait();
    let again = again.expect("the child did not keep the address");
    assert!(responds(again.addr()));
}

/// A connection the client opens and drops right away.
fn connect(addr: &SocketAddr) -> Option<TcpStream> {
    TcpStream::connect_timeout(addr, Duration::from_secs(1)).ok()
}

#[test]
fn the_address_is_exclusive() {
    let s = local_server();
    let addr = s.addr();
    // A second responder, or any socket, on the same address is refused.
    match Server::start(addr) {
        Err(Error::PortBusy { port, .. }) => assert_eq!(port, addr.port()),
        other => panic!("expected PortBusy, got {:?}", other.map(|s| s.addr())),
    }
    assert!(UdpSocket::bind(addr).is_err());
    assert!(TcpListener::bind(addr).is_err());
    // The owners list this process on both protocols.
    let mine: Vec<_> = owners(addr, None)
        .into_iter()
        .filter(|o| o.owner.pid == std::process::id())
        .map(|o| o.proto)
        .collect();
    assert!(mine.contains(&"udp") && mine.contains(&"tcp"), "{mine:?}");
    drop(s);
    // Free again once stopped.
    let again = Server::start(addr).unwrap();
    assert_eq!(again.addr(), addr);
}

#[test]
fn only_loopback_addresses() {
    assert!(Server::start("0.0.0.0:0".parse().unwrap()).is_err());
}

#[test]
fn nrpt_rules_from_the_registry() {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let t = TestKey::new("nrpt");
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (base, _) = hkcu
        .create_subkey(format!(r"{}\DnsPolicyConfig", t.base))
        .unwrap();
    let (r1, _) = base.create_subkey("{AAAA}").unwrap();
    r1.set_value("Name", &vec![".test".to_string(), ".localhost".to_string()])
        .unwrap();
    r1.set_value("GenericDNSServers", &"127.0.0.53").unwrap();
    r1.set_value("DisplayName", &NRPT_DISPLAY_NAME).unwrap();
    let (r2, _) = base.create_subkey("{BBBB}").unwrap();
    r2.set_value("Name", &".corp.example").unwrap();
    r2.set_value("GenericDNSServers", &"10.0.0.1;10.0.0.2")
        .unwrap();

    let mut rules = read_rules(&base, false);
    rules.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].namespaces, [".test", ".localhost"]);
    assert_eq!(rules[0].servers, ["127.0.0.53"]);
    assert_eq!(rules[0].display_name, "Workbench");
    assert_eq!(rules[1].namespaces, [".corp.example"]);
    assert_eq!(rules[1].servers, ["10.0.0.1", "10.0.0.2"]);

    let addr: SocketAddr = "127.0.0.53:53".parse().unwrap();
    let c = check_nrpt(rules.clone(), addr);
    assert!(c.ok(), "{c:?}");
    assert!(!c.policy);
    // Another address, another port, no rule.
    assert!(!check_nrpt(rules.clone(), "127.0.0.54:53".parse().unwrap()).ok());
    let c = check_nrpt(rules.clone(), "127.0.0.53:47053".parse().unwrap());
    assert!(!c.port_ok && !c.ok());
    let c = check_nrpt(vec![rules[1].clone()], addr);
    assert!(c.zones.iter().all(|z| z.servers.is_empty() && !z.ok));
    // A group policy rule: the local ones no longer count.
    let mut gpo = rules[1].clone();
    gpo.policy = true;
    let c = check_nrpt(vec![rules[0].clone(), gpo], addr);
    assert!(c.policy && !c.ok());
}
