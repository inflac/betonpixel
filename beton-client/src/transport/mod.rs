//! Transports: the ways to send pixels.
//!
//! To add one, create a file with a `connect` function in this folder and add it to `TRANSPORTS`.
//! What is sent per pixel is defined by the template in server/protocols/<id>.json.

mod http;
mod ping;
mod tcp;
mod udp;

use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(5);

/// An open connection to the pixelflut server.
pub trait Connection {
    /// Sends one message and returns its size in bytes. An error makes the worker reconnect.
    fn send(&mut self, message: &[u8]) -> io::Result<usize>;
}

pub struct Transport {
    pub name: &'static str,
    /// Pixels are packed into messages of up to this many bytes, 0 means one message per pixel.
    pub message_size: usize,
    /// Checks a message before anything is sent
    pub check: fn(message: &[u8]) -> io::Result<()>,
    /// With `ipv6_only`, IPv4 must not be used
    pub connect: fn(server: &str, port: u16, ipv6_only: bool) -> io::Result<Box<dyn Connection>>,
}

const TRANSPORTS: &[Transport] = &[
    Transport { name: "tcp", message_size: 256 * 1024, check: anything, connect: tcp::connect },
    Transport { name: "udp", message_size: 1200, check: anything, connect: udp::connect }, // Fits into one packet
    Transport { name: "http", message_size: 0, check: anything, connect: http::connect },
    Transport { name: "ping", message_size: 0, check: ping::check, connect: ping::connect },
];

fn anything(_message: &[u8]) -> io::Result<()> {
    Ok(())
}

pub fn find(name: &str) -> Option<&'static Transport> {
    TRANSPORTS.iter().find(|t| t.name == name)
}

/// All addresses of the server, best one first. Never empty.
fn resolve(server: &str, port: u16, ipv6_only: bool) -> io::Result<Vec<SocketAddr>> {
    let mut addresses: Vec<SocketAddr> = (server, port).to_socket_addrs()?.collect();
    if ipv6_only {
        addresses.retain(is_real_ipv6);
    }
    if addresses.is_empty() {
        let kind = if ipv6_only { "IPv6 address (IPv6 only is on)" } else { "address" };
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("'{server}' has no {kind}")));
    }
    Ok(addresses)
}

/// ::ffff:1.2.3.4 looks like IPv6, but the system sends it over IPv4
fn is_real_ipv6(address: &SocketAddr) -> bool {
    matches!(address, SocketAddr::V6(v6) if v6.ip().to_ipv4_mapped().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv6_only_never_uses_ipv4() {
        for server in ["127.0.0.1", "::ffff:127.0.0.1"] {
            assert!(resolve(server, 1, false).is_ok(), "{server}");
            assert!(resolve(server, 1, true).is_err(), "{server}");
        }
        assert_eq!(resolve("2001:db8::1", 1337, true).unwrap(), ["[2001:db8::1]:1337".parse().unwrap()]);
    }
}
