//! Turns pixels into the messages a transport sends, using the template from the server.
//! See server/protocols/ for examples and `parse` for the placeholders.

use std::collections::HashMap;
use std::io::Write;

/// Side length of the tiles in `Messages::tiled`: coordinates inside of a tile have one digit
const TILE: u32 = 10;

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
    Short,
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
            "short" => Part::Short,
            other => return Err(format!("unknown placeholder '{{{other}}}', this client may be outdated")),
        });
        rest = &rest[end + 1..];
    }
    parts.push(Part::Text(rest.to_string()));
    Ok(parts)
}

fn write_pixel(data: &mut Vec<u8>, parts: &[Part], pixel: &Pixel) {
    let [r, g, b] = pixel.rgb;
    for part in parts {
        match part {
            Part::Text(text) => data.write_all(text.as_bytes()),
            Part::X => write!(data, "{}", pixel.x),
            Part::Y => write!(data, "{}", pixel.y),
            Part::XHex => write!(data, "{:x}", pixel.x),
            Part::YHex => write!(data, "{:x}", pixel.y),
            Part::R => write!(data, "{r:02x}"),
            Part::G => write!(data, "{g:02x}"),
            Part::B => write!(data, "{b:02x}"),
            Part::Short if r == g && g == b => write!(data, "{r:02x}"),
            Part::Color | Part::Short => write!(data, "{r:02x}{g:02x}{b:02x}"),
        }
        .expect("writing to a Vec can't fail");
    }
}

/// Fills in the text that is sent once per connection. {x} and {y} are the top left corner of the drawing.
/// The pixels are made relative to it, which makes their coordinates shorter.
pub fn start(pixels: &mut [Pixel], template: &str, server: &str, port: u16) -> Result<Vec<u8>, String> {
    let x = pixels.iter().map(|p| p.x).min().unwrap_or(0);
    let y = pixels.iter().map(|p| p.y).min().unwrap_or(0);
    for pixel in pixels {
        pixel.x -= x;
        pixel.y -= y;
    }
    Ok(Messages::new(&[Pixel { x, y, rgb: [0; 3] }], template, server, port, 0, 1)?.data)
}

/// All messages of an image in one buffer.
pub struct Messages {
    data: Vec<u8>,
    ends: Vec<usize>,
    pixels: Vec<u32>,
}

impl Messages {
    /// Packs the pixels into messages of up to `message_size` bytes (0 = one message per pixel)
    /// and at most `max_pixels` pixels.
    pub fn new(pixels: &[Pixel], template: &str, server: &str, port: u16, message_size: usize, max_pixels: u32) -> Result<Self, String> {
        let parts = parse(template, server, port)?;
        let mut data = Vec::new();
        let mut ends = Vec::new();
        let mut counts = Vec::new();
        let mut count = 0;
        let mut message_start = 0;

        for pixel in pixels {
            let pixel_start = data.len();
            write_pixel(&mut data, &parts, pixel);
            // This pixel does not fit into the current message anymore
            if pixel_start > message_start && (data.len() - message_start > message_size || count >= max_pixels) {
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

    /// Like `new`, but sends `start` before every tile of 10 x 10 pixels instead of once per connection.
    /// That makes the coordinates as short as possible, but the draw pattern only applies to whole tiles.
    /// Every message begins with `start`, so the connections can send them in any order.
    pub fn tiled(pixels: &[Pixel], start: &str, template: &str, server: &str, port: u16, message_size: usize) -> Result<Self, String> {
        let start = parse(start, server, port)?;
        let parts = parse(template, server, port)?;
        let left = pixels.iter().map(|p| p.x).min().unwrap_or(0);
        let top = pixels.iter().map(|p| p.y).min().unwrap_or(0);

        // The tiles are in the order of their first pixels
        let mut index = HashMap::new();
        let mut tiles: Vec<Vec<&Pixel>> = Vec::new();
        for pixel in pixels {
            let tile = *index.entry(((pixel.x - left) / TILE, (pixel.y - top) / TILE)).or_insert_with(|| {
                tiles.push(Vec::new());
                tiles.len() - 1
            });
            tiles[tile].push(pixel);
        }

        let mut out = Self { data: Vec::new(), ends: Vec::new(), pixels: Vec::new() };
        let (mut count, mut message_start) = (0, 0);
        let (mut head, mut body) = (Vec::new(), Vec::new());
        for tile in &tiles {
            let x = left + (tile[0].x - left) / TILE * TILE;
            let y = top + (tile[0].y - top) / TILE * TILE;
            head.clear();
            write_pixel(&mut head, &start, &Pixel { x, y, rgb: [0; 3] });

            let mut head_needed = true;
            for pixel in tile {
                body.clear();
                write_pixel(&mut body, &parts, &Pixel { x: pixel.x - x, y: pixel.y - y, rgb: pixel.rgb });
                let size = body.len() + if head_needed { head.len() } else { 0 };
                if count > 0 && out.data.len() - message_start + size > message_size {
                    out.ends.push(out.data.len());
                    out.pixels.push(count);
                    count = 0;
                    message_start = out.data.len();
                    head_needed = true;
                }
                if head_needed {
                    out.data.extend_from_slice(&head);
                    head_needed = false;
                }
                out.data.extend_from_slice(&body);
                count += 1;
            }
        }
        if count > 0 {
            out.ends.push(out.data.len());
            out.pixels.push(count);
        }
        Ok(out)
    }

    /// Size of all messages in bytes
    pub fn size(&self) -> usize {
        self.data.len()
    }

    /// Repeats a small image, because few large writes are faster than many small ones.
    pub fn fill(&mut self, message_size: usize) {
        if self.len() == 1 {
            let times = (message_size / self.data.len()).max(1);
            self.data = self.data.repeat(times);
            self.ends = vec![self.data.len()];
            self.pixels[0] *= times as u32;
        }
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
        let m = Messages::new(&pixels, template, "host", 1234, message_size, u32::MAX).unwrap();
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
        let count = |size, max_pixels| {
            let m = Messages::new(&pixels, "PX {x} {y} {color}\n", "", 0, size, max_pixels).unwrap();
            (0..m.len()).map(|i| m.pixels(i)).collect::<Vec<_>>()
        };
        assert_eq!(count(0, 9), [1, 1, 1]);
        assert_eq!(count(30, 9), [2, 1]);
        assert_eq!(count(1000, 9), [3]);
        assert_eq!(count(1000, 2), [2, 1]);
    }

    #[test]
    fn fills_all_placeholders() {
        assert_eq!(
            render("{server}:{port}/{x}/{y}/{xhex}/{yhex}/{r}/{g}/{b}/{color}", 0)[0],
            "host:1234/10/2/a/2/ff/00/0a/ff000a"
        );
    }

    #[test]
    fn short_uses_two_digits_only_for_gray() {
        let pixels = [Pixel { x: 1, y: 2, rgb: [12; 3] }, Pixel { x: 1, y: 2, rgb: [12, 12, 13] }];
        let m = Messages::new(&pixels, "{short}\n", "", 0, 100, 9).unwrap();
        assert_eq!(m.get(0), b"0c\n0c0c0d\n");
    }

    #[test]
    fn start_moves_the_pixels() {
        let mut pixels = [Pixel { x: 1500, y: 5010, rgb: [0; 3] }, Pixel { x: 1507, y: 5000, rgb: [0; 3] }];
        assert_eq!(start(&mut pixels, "OFFSET {x} {y}\n", "", 0).unwrap(), b"OFFSET 1500 5000\n");
        assert_eq!(pixels.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), [(0, 10), (7, 0)]);
    }

    /// Plays the messages back in the given order, like a server that knows OFFSET.
    fn play<'a>(messages: impl Iterator<Item = &'a [u8]>) -> Vec<(u32, u32, String)> {
        let mut out = Vec::new();
        let (mut left, mut top) = (9999, 9999); // Whatever the connection sent before
        for message in messages {
            for line in std::str::from_utf8(message).unwrap().lines() {
                let words: Vec<&str> = line.split(' ').collect();
                let (x, y): (u32, u32) = (words[1].parse().unwrap(), words[2].parse().unwrap());
                match words[0] {
                    "OFFSET" => (left, top) = (x, y),
                    _ => {
                        assert!(x < 10 && y < 10, "{line}");
                        out.push((left + x, top + y, words[3].to_string()));
                    }
                }
            }
            (left, top) = (9999, 9999);
        }
        out.sort();
        out
    }

    #[test]
    fn tiles_contain_every_pixel_once_in_any_message_order() {
        let pixels: Vec<Pixel> = (0..37 * 23).map(|i| Pixel { x: 1503 + i % 37, y: 98 + i / 37, rgb: [i as u8, 1, 2] }).collect();
        let mut expected: Vec<_> = pixels.iter().map(|p| (p.x, p.y, format!("{:02x}0102", p.rgb[0]))).collect();
        expected.sort();
        for size in [0, 100, 1000, 1 << 20] {
            let mut m = Messages::tiled(&pixels, "OFFSET {x} {y}\n", "PX {x} {y} {short}\n", "", 0, size).unwrap();
            assert_eq!(play((0..m.len()).rev().map(|i| m.get(i))), expected, "{size}");
            assert_eq!((0..m.len()).map(|i| m.pixels(i)).sum::<u32>(), 37 * 23);
            if size >= 100 {
                assert!((0..m.len()).all(|i| m.get(i).len() <= size));
            }
            let single = m.len() == 1;
            m.fill(1 << 20);
            if single {
                assert!(m.size() > 1 << 19 && m.size() <= 1 << 20);
                assert_eq!(play([m.get(0)].into_iter()).len(), m.pixels(0) as usize);
            }
        }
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
            let m = Messages::new(&pixels, json["template"].as_str().unwrap(), server, 1234, 0, 1).unwrap();
            assert_eq!(m.get(0), b"2001:678:ed0:1225:960:540:75b5:4b00");
            assert_eq!(m.get(1), b"2001:678:ed0:1225:1280:720:dc00:6700");
        }
    }

    #[test]
    fn rejects_broken_templates() {
        for template in ["{foo}", "PX {x"] {
            assert!(Messages::new(&[], template, "", 0, 0, 1).is_err(), "{template}");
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
            for template in [field("template"), json["start"].as_str().unwrap_or("")] {
                parse(template, "host", 1234).unwrap_or_else(|e| panic!("{file}: {e}"));
            }
        }
    }
}
