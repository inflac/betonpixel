//! One GET request per pixel, the message is the URL.

use std::io;
use std::net::{IpAddr, Ipv6Addr};

use reqwest::blocking::Client;

use super::{Connection, TIMEOUT};

struct Http {
    client: Client,
    warned: bool,
}

pub fn connect(_server: &str, _port: u16, ipv6_only: bool) -> io::Result<Box<dyn Connection>> {
    // With a local IPv6 address, only the IPv6 addresses of the server are used
    let local = ipv6_only.then_some(IpAddr::V6(Ipv6Addr::UNSPECIFIED));
    let client = Client::builder().timeout(TIMEOUT).local_address(local).build().map_err(io::Error::other)?;
    Ok(Box::new(Http { client, warned: false }))
}

impl Connection for Http {
    fn send(&mut self, message: &[u8]) -> io::Result<usize> {
        let url = std::str::from_utf8(message).map_err(io::Error::other)?;
        let response = self.client.get(url).send().map_err(io::Error::other)?;
        let status = response.status();
        // Read the body, otherwise the connection can't be reused
        response.bytes().map_err(io::Error::other)?;

        // Keep going, a single pixel outside of the canvas can be the reason
        if !status.is_success() && !self.warned {
            crate::log!("HTTP {status} for {url} (only reported once)");
            self.warned = true;
        }
        Ok(message.len()) // Only the URL, the headers are not known here
    }
}
