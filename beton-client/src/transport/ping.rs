//! One ICMPv6 echo request per pixel, the message is the IPv6 address that encodes the pixel.

use std::io;
use std::net::{Ipv6Addr, SocketAddrV6};
use std::thread;
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

use super::{Connection, TIMEOUT};

const ECHO_REQUEST: u8 = 128;
const IPV6_HEADER: usize = 40; // Contains the pixel, so it counts as sent data
const ENOBUFS: i32 = 105; // Linux
const RETRY_DELAY: Duration = Duration::from_millis(1);

struct Ping(Socket);

pub fn connect(_server: &str, _port: u16, _ipv6_only: bool) -> io::Result<Box<dyn Connection>> {
    // Unprivileged ping socket, or a raw socket (needs root or CAP_NET_RAW) where those are disabled
    let socket = Socket::new(Domain::IPV6, Type::DGRAM, Some(Protocol::ICMPV6))
        .or_else(|_| Socket::new(Domain::IPV6, Type::RAW, Some(Protocol::ICMPV6)))?;
    Ok(Box::new(Ping(socket)))
}

pub fn check(message: &[u8]) -> io::Result<()> {
    parse_address(message).map(|_| ())
}

fn parse_address(message: &[u8]) -> io::Result<Ipv6Addr> {
    let address = String::from_utf8_lossy(message);
    address.parse().map_err(|_| {
        io::Error::new(io::ErrorKind::InvalidInput, format!("'{address}' is not an IPv6 address"))
    })
}

/// The network is slower than we send. Linux never blocks on ping sockets, even if they are in
/// blocking mode, but reports a full send buffer as an error.
fn buffer_full(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::WouldBlock || (cfg!(target_os = "linux") && e.raw_os_error() == Some(ENOBUFS))
}

impl Connection for Ping {
    fn send(&mut self, message: &[u8]) -> io::Result<usize> {
        let target = SocketAddrV6::new(parse_address(message)?, 0, 0, 0);
        // Type, code, checksum (filled in by the kernel), id, sequence number
        let packet = [ECHO_REQUEST, 0, 0, 0, 0, 0, 0, 0];
        let target = target.into();
        let mut full_since = None;
        loop {
            match self.0.send_to(&packet, &target) {
                Err(e) if buffer_full(&e) && full_since.get_or_insert_with(Instant::now).elapsed() < TIMEOUT => {
                    thread::sleep(RETRY_DELAY);
                }
                result => return result.map(|size| IPV6_HEADER + size),
            }
        }
    }
}
