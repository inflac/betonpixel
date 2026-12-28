use std::io::{self, Write};
use std::net::TcpStream;

use super::{resolve, Connection, TIMEOUT};

struct Tcp(TcpStream);

pub fn connect(server: &str, port: u16, ipv6_only: bool) -> io::Result<Box<dyn Connection>> {
    // Try the next address if one doesn't work, e.g. IPv4 if IPv6 is down
    let mut result = Err(io::ErrorKind::NotFound.into());
    for address in resolve(server, port, ipv6_only)? {
        result = TcpStream::connect_timeout(&address, TIMEOUT);
        if result.is_ok() {
            break;
        }
    }
    let stream = result?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    Ok(Box::new(Tcp(stream)))
}

impl Connection for Tcp {
    fn send(&mut self, message: &[u8]) -> io::Result<usize> {
        self.0.write_all(message).map(|_| message.len())
    }
}
