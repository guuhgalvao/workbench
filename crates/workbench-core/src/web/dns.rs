//! The DNS of the local domains (phase 10).
//!
//! A minimal responder, part of the tray, for `*.test` and `*.localhost`:
//! - `A` → `127.0.0.1`, `AAAA` → `::1` (`ANY` → both); any other type of a
//!   local name gets "no data";
//! - every other name: `REFUSED`. It never forwards a query;
//! - malformed queries: `FORMERR`, or no answer at all when the header
//!   cannot be read or the message is a response.
//!
//! The Windows rule (NRPT, `scripts\phase10\dns-ADMIN.ps1`, run by the
//! user) sends the two suffixes to it. The rule is only read here
//! ([`nrpt_rules`]), never written.
//!
//! [`Server`] answers on UDP and TCP, on one loopback address, with
//! `SO_EXCLUSIVEADDRUSE` so that no other socket can take the address
//! while it runs (the ICS of Windows holds `0.0.0.0:53`).

use std::io::{self, Read, Write};
use std::net::{
    IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket,
};
use std::os::windows::io::{FromRawSocket, RawSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::Serialize;

use crate::error::{Error, Result};
use crate::services::supervisor::{self, PortOwner};

mod client;
mod nrpt;
mod owners;
mod server;
mod status;
mod wire;

pub use client::*;
pub use nrpt::*;
pub use owners::*;
pub use server::*;
pub use status::*;
pub use wire::*;

#[cfg(test)]
mod tests;
