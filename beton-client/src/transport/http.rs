//! One GET request per pixel, the message is the URL.

use std::io;

use reqwest::blocking::Client;

use super::{Connection, TIMEOUT};

struct Http {
    client: Client,
    warned: bool,
}

pub fn connect(_server: &str, _port: u16) -> io::Result<Box<dyn Connection>> {
    let client = Client::builder().timeout(TIMEOUT).build().map_err(io::Error::other)?;
    Ok(Box::new(Http { client, warned: false }))
}

impl Connection for Http {
    fn send(&mut self, message: &[u8]) -> io::Result<()> {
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
        Ok(())
    }
}
