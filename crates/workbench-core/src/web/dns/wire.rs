//! The DNS protocol: names, headers, the answer of the responder ([`handle`])
//! and the messages of the client.

use super::*;

/// The suffixes answered (lowercase, without dots).
pub const ZONES: [&str; 2] = ["test", "localhost"];

/// The TTL of the answers, in seconds.
pub const TTL: u32 = 60;

/// The largest query read (UDP or TCP); longer ones are dropped.
pub const MAX_MESSAGE: usize = 4096;

/// A name on the wire, with its length bytes and the final zero.
const MAX_NAME: usize = 255;

pub const TYPE_A: u16 = 1;

pub const TYPE_AAAA: u16 = 28;

pub const TYPE_ANY: u16 = 255;

const TYPE_IXFR: u16 = 251;

const TYPE_AXFR: u16 = 252;

const CLASS_IN: u16 = 1;

pub const LOOPBACK_V4: Ipv4Addr = Ipv4Addr::LOCALHOST;

pub const LOOPBACK_V6: Ipv6Addr = Ipv6Addr::LOCALHOST;

// ------------------------------------------------------------------ messages

/// The response code of a DNS message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rcode {
    NoError,
    FormErr,
    ServFail,
    NxDomain,
    NotImp,
    Refused,
    Other(u8),
}

impl Rcode {
    fn code(self) -> u8 {
        match self {
            Rcode::NoError => 0,
            Rcode::FormErr => 1,
            Rcode::ServFail => 2,
            Rcode::NxDomain => 3,
            Rcode::NotImp => 4,
            Rcode::Refused => 5,
            Rcode::Other(c) => c,
        }
    }

    fn from_code(c: u8) -> Rcode {
        match c {
            0 => Rcode::NoError,
            1 => Rcode::FormErr,
            2 => Rcode::ServFail,
            3 => Rcode::NxDomain,
            4 => Rcode::NotImp,
            5 => Rcode::Refused,
            c => Rcode::Other(c),
        }
    }
}

impl std::fmt::Display for Rcode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Rcode::NoError => f.write_str("NOERROR"),
            Rcode::FormErr => f.write_str("FORMERR"),
            Rcode::ServFail => f.write_str("SERVFAIL"),
            Rcode::NxDomain => f.write_str("NXDOMAIN"),
            Rcode::NotImp => f.write_str("NOTIMP"),
            Rcode::Refused => f.write_str("REFUSED"),
            Rcode::Other(c) => write!(f, "RCODE {c}"),
        }
    }
}

/// Whether `name` (`tenant.app.test`, with or without the final dot, any
/// case) is answered.
pub fn in_zone(name: &str) -> bool {
    let name = name.trim_end_matches('.');
    let last = name.rsplit('.').next().unwrap_or("");
    !name.is_empty() && ZONES.iter().any(|z| last.eq_ignore_ascii_case(z))
}

/// Reads an uncompressed name at `at`: its labels (lowercase) and the
/// offset after it. `None` when it is cut, too long, or uses compression
/// (or the reserved label types).
fn read_name(msg: &[u8], at: usize) -> Option<(Vec<Vec<u8>>, usize)> {
    let start = at;
    let mut at = at;
    let mut labels = Vec::new();
    loop {
        let len = *msg.get(at)? as usize;
        if len & 0xC0 != 0 {
            return None;
        }
        at += 1;
        if len == 0 {
            break;
        }
        let label = msg.get(at..at + len)?;
        labels.push(label.to_ascii_lowercase());
        at += len;
        if at - start >= MAX_NAME {
            return None;
        }
    }
    (at - start <= MAX_NAME).then_some((labels, at))
}

fn labels_in_zone(labels: &[Vec<u8>]) -> bool {
    labels
        .last()
        .is_some_and(|l| ZONES.iter().any(|z| l.as_slice() == z.as_bytes()))
}

fn header(id: [u8; 2], opcode: u8, rd: bool, aa: bool, rcode: Rcode, qd: u16, an: u16) -> Vec<u8> {
    let mut flags: u16 = 0x8000 | (u16::from(opcode & 0x0F) << 11) | u16::from(rcode.code() & 0x0F);
    if aa {
        flags |= 0x0400;
    }
    if rd {
        flags |= 0x0100;
    }
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&id);
    out.extend_from_slice(&flags.to_be_bytes());
    out.extend_from_slice(&qd.to_be_bytes());
    out.extend_from_slice(&an.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out
}

/// The answer to one query, or `None` when nothing is sent back (a message
/// shorter than a header, longer than [`MAX_MESSAGE`], or a response).
pub fn handle(msg: &[u8]) -> Option<Vec<u8>> {
    if msg.len() < 12 || msg.len() > MAX_MESSAGE {
        return None;
    }
    let id = [msg[0], msg[1]];
    let flags = u16::from_be_bytes([msg[2], msg[3]]);
    if flags & 0x8000 != 0 {
        // A response: never answered, so two servers cannot loop.
        return None;
    }
    let opcode = ((flags >> 11) & 0x0F) as u8;
    let rd = flags & 0x0100 != 0;
    let count = |i: usize| u16::from_be_bytes([msg[4 + 2 * i], msg[5 + 2 * i]]);
    if opcode != 0 {
        return Some(header(id, opcode, rd, false, Rcode::NotImp, 0, 0));
    }
    let formerr = || Some(header(id, 0, rd, false, Rcode::FormErr, 0, 0));
    // One question; only the OPT record of EDNS may follow (ignored).
    if count(0) != 1 || count(1) != 0 || count(2) != 0 || count(3) > 1 {
        return formerr();
    }
    let Some((labels, end)) = read_name(msg, 12) else {
        return formerr();
    };
    let Some(tc) = msg.get(end..end + 4) else {
        return formerr();
    };
    let qtype = u16::from_be_bytes([tc[0], tc[1]]);
    let qclass = u16::from_be_bytes([tc[2], tc[3]]);
    let question = &msg[12..end + 4];

    let local = labels_in_zone(&labels);
    let (rcode, addrs): (Rcode, Vec<IpAddr>) = if !local || qclass != CLASS_IN {
        (Rcode::Refused, Vec::new())
    } else {
        match qtype {
            TYPE_A => (Rcode::NoError, vec![IpAddr::V4(LOOPBACK_V4)]),
            TYPE_AAAA => (Rcode::NoError, vec![IpAddr::V6(LOOPBACK_V6)]),
            TYPE_ANY => (
                Rcode::NoError,
                vec![IpAddr::V4(LOOPBACK_V4), IpAddr::V6(LOOPBACK_V6)],
            ),
            TYPE_AXFR | TYPE_IXFR => (Rcode::Refused, Vec::new()),
            // HTTPS, MX, TXT…: the name exists, with no data of that type.
            _ => (Rcode::NoError, Vec::new()),
        }
    };
    let aa = local && rcode == Rcode::NoError;
    let mut out = header(id, 0, rd, aa, rcode, 1, addrs.len() as u16);
    out.extend_from_slice(question);
    for a in addrs {
        // The name is a pointer to the question (offset 12).
        out.extend_from_slice(&[0xC0, 0x0C]);
        let (t, data): (u16, Vec<u8>) = match a {
            IpAddr::V4(v) => (TYPE_A, v.octets().to_vec()),
            IpAddr::V6(v) => (TYPE_AAAA, v.octets().to_vec()),
        };
        out.extend_from_slice(&t.to_be_bytes());
        out.extend_from_slice(&CLASS_IN.to_be_bytes());
        out.extend_from_slice(&TTL.to_be_bytes());
        out.extend_from_slice(&(data.len() as u16).to_be_bytes());
        out.extend_from_slice(&data);
    }
    Some(out)
}

// ------------------------------------------------------------------ client

/// A query with recursion desired, as a resolver sends it.
pub fn encode_query(id: u16, name: &str, qtype: u16) -> std::result::Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&0x0100u16.to_be_bytes());
    out.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
    let name = name.trim_end_matches('.');
    let start = out.len();
    if !name.is_empty() {
        for label in name.split('.') {
            if label.is_empty() || label.len() > 63 {
                return Err(format!("'{name}' is not a valid DNS name"));
            }
            out.push(label.len() as u8);
            out.extend_from_slice(label.as_bytes());
        }
    }
    out.push(0);
    if out.len() - start > MAX_NAME {
        return Err(format!("'{name}' is longer than 255 bytes"));
    }
    out.extend_from_slice(&qtype.to_be_bytes());
    out.extend_from_slice(&CLASS_IN.to_be_bytes());
    Ok(out)
}

/// What a server answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub rcode: Rcode,
    pub authoritative: bool,
    pub addrs: Vec<IpAddr>,
}

/// Skips a name (compressed or not) at `at`.
fn skip_name(msg: &[u8], mut at: usize) -> Option<usize> {
    for _ in 0..128 {
        let len = *msg.get(at)? as usize;
        if len & 0xC0 == 0xC0 {
            msg.get(at + 1)?;
            return Some(at + 2);
        }
        if len & 0xC0 != 0 {
            return None;
        }
        at += 1 + len;
        if len == 0 {
            return Some(at);
        }
    }
    None
}

/// Reads the response to the query `id`: the code and the A/AAAA records.
pub fn decode_response(msg: &[u8], id: u16) -> std::result::Result<Answer, String> {
    let bad = || "malformed DNS response".to_string();
    if msg.len() < 12 {
        return Err(bad());
    }
    if u16::from_be_bytes([msg[0], msg[1]]) != id {
        return Err("the response is for another query".into());
    }
    let flags = u16::from_be_bytes([msg[2], msg[3]]);
    if flags & 0x8000 == 0 {
        return Err("the message is not a response".into());
    }
    let qd = u16::from_be_bytes([msg[4], msg[5]]);
    let an = u16::from_be_bytes([msg[6], msg[7]]);
    let mut at = 12;
    for _ in 0..qd {
        at = skip_name(msg, at).ok_or_else(bad)? + 4;
    }
    let mut addrs = Vec::new();
    for _ in 0..an {
        at = skip_name(msg, at).ok_or_else(bad)?;
        let rr = msg.get(at..at + 10).ok_or_else(bad)?;
        let t = u16::from_be_bytes([rr[0], rr[1]]);
        let len = u16::from_be_bytes([rr[8], rr[9]]) as usize;
        at += 10;
        let data = msg.get(at..at + len).ok_or_else(bad)?;
        at += len;
        match (t, len) {
            (TYPE_A, 4) => addrs.push(IpAddr::V4(Ipv4Addr::new(
                data[0], data[1], data[2], data[3],
            ))),
            (TYPE_AAAA, 16) => {
                let mut o = [0u8; 16];
                o.copy_from_slice(data);
                addrs.push(IpAddr::V6(Ipv6Addr::from(o)));
            }
            _ => {}
        }
    }
    Ok(Answer {
        rcode: Rcode::from_code((flags & 0x0F) as u8),
        authoritative: flags & 0x0400 != 0,
        addrs,
    })
}

pub(super) fn query_id() -> u16 {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    (n ^ std::process::id()) as u16
}
