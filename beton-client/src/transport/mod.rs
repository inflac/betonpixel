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
    /// Sends one message. An error makes the worker reconnect.
    fn send(&mut self, message: &[u8]) -> io::Result<()>;
}

pub struct Transport {
    pub name: &'static str,
    /// Pixels are packed into messages of up to this many bytes, 0 means one message per pixel.
    pub message_size: usize,
    /// Checks a message before anything is sent
    pub check: fn(message: &[u8]) -> io::Result<()>,
    pub connect: fn(server: &str, port: u16) -> io::Result<Box<dyn Connection>>,
}

const TRANSPORTS: &[Transport] = &[
    Transport { name: "tcp", message_size: 16 * 1024, check: anything, connect: tcp::connect },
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

fn resolve(server: &str, port: u16) -> io::Result<SocketAddr> {
    (server, port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no address for '{server}'")))
}
