//! Turns pixels into the messages a transport sends, using the template from the server.
//! See "Protocols" in the README.

use std::io::Write;

pub struct Pixel {
    pub x: u32,
    pub y: u32,
    pub rgb: [u8; 3],
}

enum Part {
    Text(String),
    X,
    Y,
    XHex,
    YHex,
    R,
    G,
    B,
    Color,
}

fn parse(template: &str, server: &str, port: u16) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let end = start + rest[start..].find('}').ok_or("missing '}'")?;
        parts.push(Part::Text(rest[..start].to_string()));
        parts.push(match &rest[start + 1..end] {
            "server" => Part::Text(server.to_string()),
            "port" => Part::Text(port.to_string()),
            "x" => Part::X,
            "y" => Part::Y,
            "xhex" => Part::XHex,
            "yhex" => Part::YHex,
            "r" => Part::R,
            "g" => Part::G,
            "b" => Part::B,
            "color" => Part::Color,
            other => return Err(format!("unknown placeholder '{{{other}}}'")),
        });
        rest = &rest[end + 1..];
    }
    parts.push(Part::Text(rest.to_string()));
    Ok(parts)
}

/// All messages of an image in one buffer.
pub struct Messages {
    data: Vec<u8>,
    ends: Vec<usize>,
    pixels: Vec<u32>,
}

impl Messages {
    /// Packs the pixels into messages of up to `message_size` bytes (0 = one message per pixel).
    pub fn new(pixels: &[Pixel], template: &str, server: &str, port: u16, message_size: usize) -> Result<Self, String> {
        let parts = parse(template, server, port)?;
        let mut data = Vec::new();
        let mut ends = Vec::new();
        let mut counts = Vec::new();
        let mut count = 0;
        let mut message_start = 0;

        for pixel in pixels {
            let pixel_start = data.len();
            let [r, g, b] = pixel.rgb;
            for part in &parts {
                match part {
                    Part::Text(text) => data.write_all(text.as_bytes()),
                    Part::X => write!(data, "{}", pixel.x),
                    Part::Y => write!(data, "{}", pixel.y),
                    Part::XHex => write!(data, "{:x}", pixel.x),
                    Part::YHex => write!(data, "{:x}", pixel.y),
                    Part::R => write!(data, "{r:02x}"),
                    Part::G => write!(data, "{g:02x}"),
                    Part::B => write!(data, "{b:02x}"),
                    Part::Color => write!(data, "{r:02x}{g:02x}{b:02x}"),
                }
                .map_err(|e| e.to_string())?;
            }
            // This pixel does not fit into the current message anymore
            if pixel_start > message_start && data.len() - message_start > message_size {
                ends.push(pixel_start);
                counts.push(count);
                count = 0;
                message_start = pixel_start;
            }
            count += 1;
        }
        if data.len() > message_start {
            ends.push(data.len());
            counts.push(count);
        }
        Ok(Self { data, ends, pixels: counts })
    }

    pub fn len(&self) -> usize {
        self.ends.len()
    }

    /// Number of pixels in a message
    pub fn pixels(&self, i: usize) -> u32 {
        self.pixels[i]
    }

    pub fn get(&self, i: usize) -> &[u8] {
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        &self.data[start..self.ends[i]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(template: &str, message_size: usize) -> Vec<String> {
        let pixels = [
            Pixel { x: 10, y: 2, rgb: [255, 0, 10] },
            Pixel { x: 11, y: 2, rgb: [1, 2, 3] },
            Pixel { x: 12, y: 2, rgb: [1, 2, 3] },
        ];
        let m = Messages::new(&pixels, template, "host", 1234, message_size).unwrap();
        (0..m.len()).map(|i| String::from_utf8(m.get(i).to_vec()).unwrap()).collect()
    }

    #[test]
    fn packs_whole_pixels_into_messages() {
        let line = "PX {x} {y} {color}\n"; // 15 bytes per pixel
        assert_eq!(render(line, 0), ["PX 10 2 ff000a\n", "PX 11 2 010203\n", "PX 12 2 010203\n"]);
        assert_eq!(render(line, 30), ["PX 10 2 ff000a\nPX 11 2 010203\n", "PX 12 2 010203\n"]);
        assert_eq!(render(line, 1000).len(), 1);
    }

    #[test]
    fn counts_pixels_per_message() {
        let pixels: Vec<Pixel> = (10..13).map(|x| Pixel { x, y: 2, rgb: [0; 3] }).collect();
        let count = |size| {
            let m = Messages::new(&pixels, "PX {x} {y} {color}\n", "", 0, size).unwrap();
            (0..m.len()).map(|i| m.pixels(i)).collect::<Vec<_>>()
        };
        assert_eq!(count(0), [1, 1, 1]);
        assert_eq!(count(30), [2, 1]);
        assert_eq!(count(1000), [3]);
    }

    #[test]
    fn fills_all_placeholders() {
        assert_eq!(
            render("{server}:{port}/{x}/{y}/{xhex}/{yhex}/{r}/{g}/{b}/{color}", 0)[0],
            "host:1234/10/2/a/2/ff/00/0a/ff000a"
        );
    }

    /// Example from https://pixelpings.ffmuc.net/
    #[test]
    fn ping_template_matches_pixelpings() {
        let files = [
            (include_str!("../../server/protocols/ping.json"), "2001:678:ed0:1225"),
            (include_str!("../../server/protocols/pixelpings.json"), "pixelflut.example"),
        ];
        for (file, server) in files {
            let json: serde_json::Value = serde_json::from_str(file).unwrap();
            let pixels = [
                Pixel { x: 960, y: 540, rgb: [0x75, 0xb5, 0x4b] },
                Pixel { x: 1280, y: 720, rgb: [0xdc, 0x00, 0x67] },
            ];
            let m = Messages::new(&pixels, json["template"].as_str().unwrap(), server, 1234, 0).unwrap();
            assert_eq!(m.get(0), b"2001:678:ed0:1225:960:540:75b5:4b00");
            assert_eq!(m.get(1), b"2001:678:ed0:1225:1280:720:dc00:6700");
        }
    }

    #[test]
    fn rejects_broken_templates() {
        for template in ["{foo}", "PX {x"] {
            assert!(Messages::new(&[], template, "", 0, 0).is_err(), "{template}");
        }
    }

    /// Checks every protocol in server/protocols, so new ones can be tested with `cargo test`.
    #[test]
    fn all_server_protocols_are_valid() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../server/protocols");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().map_or(true, |e| e != "json") {
                continue;
            }
            let file = path.display();
            let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
                .unwrap_or_else(|e| panic!("{file}: {e}"));
            let field = |name: &str| json[name].as_str().unwrap_or_else(|| panic!("{file}: \"{name}\" is missing"));
            field("name");
            let transport = field("transport");
            assert!(crate::transport::find(transport).is_some(), "{file}: unknown transport '{transport}'");
            parse(field("template"), "host", 1234).unwrap_or_else(|e| panic!("{file}: {e}"));
        }
    }
}
