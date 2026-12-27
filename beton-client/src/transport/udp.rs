use std::io;
use std::net::UdpSocket;

use super::{resolve, Connection};

struct Udp(UdpSocket);

pub fn connect(server: &str, port: u16) -> io::Result<Box<dyn Connection>> {
    let target = resolve(server, port)?;
    let socket = UdpSocket::bind(if target.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" })?;
    socket.connect(target)?;
    Ok(Box::new(Udp(socket)))
}

impl Connection for Udp {
    fn send(&mut self, message: &[u8]) -> io::Result<()> {
        self.0.send(message).map(|_| ())
    }
}
