use std::io::{self, Write};
use std::net::TcpStream;

use super::{resolve, Connection, TIMEOUT};

struct Tcp(TcpStream);

pub fn connect(server: &str, port: u16) -> io::Result<Box<dyn Connection>> {
    let stream = TcpStream::connect_timeout(&resolve(server, port)?, TIMEOUT)?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    Ok(Box::new(Tcp(stream)))
}

impl Connection for Tcp {
    fn send(&mut self, message: &[u8]) -> io::Result<()> {
        self.0.write_all(message)
    }
}
