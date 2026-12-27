mod limiter;
mod message;
mod pattern;
mod sections;
mod status;
mod transport;

use std::collections::hash_map::RandomState;
use std::error::Error;
use std::hash::BuildHasher;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::thread;
use std::time::Duration;

use clap::Parser;
use reqwest::blocking::Client;
use serde::Deserialize;

use limiter::Limiter;
use message::{Messages, Pixel};
use transport::Transport;

const CONFIG_INTERVAL: Duration = Duration::from_secs(15);
const RECONNECT_DELAY: Duration = Duration::from_secs(2);

//
// ================= CLI =================
//
#[derive(Parser, Debug)]
#[command(author, version, about)]
struct Args {
    #[arg(short, long)]
    server: String,

    #[arg(short, long)]
    token: String,

    /// Connections that send at the same time
    #[arg(short, long, default_value_t = 4)]
    connections: usize,
}

//
// ================= CONFIG =================
//
#[derive(Debug, Deserialize, Clone, PartialEq)]
struct Config {
    draw_mode: String,
    // Only shown to the user, `transport` and `template` are what counts
    protocol: Option<String>,
    // Formula of the draw pattern, see pattern.rs. Missing on old servers.
    draw_key: Option<String>,
    image_path: String,
    offset_x: i32,
    offset_y: i32,
    port: u16,
    server: String,
    // How and what to send per pixel, see transport/ and message.rs. Old servers only know TCP.
    #[serde(default = "default_transport")]
    transport: String,
    #[serde(default = "default_template")]
    template: String,
    // Maximum of pixels per second for this client (all workers together)
    rate: Option<u32>,
    // Canvas size, pixels outside are not sent
    width: Option<u32>,
    height: Option<u32>,
    // Side length of the sections, see sections.rs. Missing: the image is drawn as a whole.
    section_size: Option<u32>,
    // This client draws every `parts`-th section, starting with `part`
    #[serde(default)]
    part: usize,
    #[serde(default = "default_parts")]
    parts: usize,
    // Changes on every upload, even when image_path stays the same
    // (uploads are always saved as pixelimg.<ext>), so it must be part of the comparison.
    last_update: Option<String>,
}

impl Config {
    /// Everything worth showing to the user
    fn describe(&self) -> Vec<(&'static str, String)> {
        let or = |value: Option<u32>, default: &str| value.map_or(default.to_string(), |v| v.to_string());
        vec![
            ("Protocol", self.protocol.as_ref().unwrap_or(&self.transport).clone()),
            ("Template", self.template.trim_end().to_string()),
            ("Server", format!("{} port {}", self.server, self.port)),
            ("Offset", format!("{}, {}", self.offset_x, self.offset_y)),
            ("Canvas", format!("{} x {}", or(self.width, "any"), or(self.height, "any"))),
            ("Limit", self.rate.map_or("unlimited".to_string(), |r| format!("{r} px/s"))),
            ("Pattern", self.draw_mode.clone()),
            ("Sections", match self.section_size {
                Some(size) => format!("{size} px, part {} of {}", self.part + 1, self.parts),
                None => "off".to_string(),
            }),
            ("Image", format!("{}, updated {}", self.image_path, self.last_update.as_deref().unwrap_or("-"))),
        ]
    }

    /// Prints the settings, or only what changed compared to the old ones.
    fn print_changes(&self, old: Option<&Config>) {
        let old = old.map(Config::describe);
        for (i, (name, value)) in self.describe().iter().enumerate() {
            match old.as_ref().map(|old| &old[i].1) {
                None => log!("   {name}: {value}"),
                Some(old) if old != value => log!("   {name}: {old} -> {value}"),
                Some(_) => {}
            }
        }
    }
}

fn default_parts() -> usize {
    1
}

fn default_transport() -> String {
    "tcp".to_string()
}

fn default_template() -> String {
    "PX {x} {y} {color}\n".to_string()
}

//
// ================= IMAGE LOADING =================
//
fn load_image(bytes: &[u8]) -> Result<(Vec<[u16; 6]>, u32, u32), image::ImageError> {
    let img = image::load_from_memory(bytes)?.to_rgba8();

    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity((w * h) as usize);

    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            if p[3] > 0 {
                out.push([x as u16, y as u16, p[0] as u16, p[1] as u16, p[2] as u16, p[3] as u16]);
            }
        }
    }

    Ok((out, w, h))
}

//
// ================= WORKER =================
//
/// Sends the messages in a loop. The workers share the image: each one sends every
/// `workers`-th message and moves on by one each round, so no gap stays if a worker fails.
fn worker(
    id: usize,
    workers: usize,
    running: Arc<AtomicBool>,
    cfg: Arc<Config>,
    transport: &'static Transport,
    messages: Arc<Messages>,
    messages_per_second: Option<f64>,
) {
    thread::spawn(move || {
        let mut round = id;
        let mut limiter = messages_per_second.map(Limiter::new);

        while running.load(Ordering::Relaxed) {
            let mut connection = match (transport.connect)(&cfg.server, cfg.port) {
                Ok(c) => c,
                Err(e) => {
                    status::log_error(&format!("Connecting to {} port {} failed: {e}", cfg.server, cfg.port));
                    thread::sleep(RECONNECT_DELAY);
                    continue;
                }
            };

            let connected = status::Connected::new();
            let mut failed = false;

            'connected: loop {
                for i in (round % workers..messages.len()).step_by(workers) {
                    if !running.load(Ordering::Relaxed) {
                        break 'connected;
                    }
                    if let Some(limiter) = &mut limiter {
                        limiter.wait();
                    }
                    let result = connection.send(messages.get(i));
                    if result.is_ok() {
                        status::add_pixels(messages.pixels(i));
                    }
                    if let Err(e) = result {
                        status::log_error(&format!("Sending failed: {e}"));
                        failed = true;
                        round += 1;
                        break 'connected;
                    }
                }
                round += 1;
            }

            // Close the connection first, so it isn't shown as open while waiting
            drop(connection);
            drop(connected);
            if failed {
                thread::sleep(RECONNECT_DELAY);
            }
        }
    });
}

//
// ================= MAIN =================
//
fn fetch_config(client: &Client, args: &Args, instance: &str) -> Result<Config, Box<dyn Error>> {
    let text = client
        .get(format!("{}/get_config", args.server))
        .header("X-API-Token", &args.token)
        .header("X-Client-Instance", instance)
        .send()?
        .error_for_status()?
        .text()?;
    // The server answers with the start page if the token or the IP is wrong
    serde_json::from_str(&text).map_err(|e| format!("no valid config, check token and IP ({e})").into())
}

/// Downloads the image and prepares everything the workers need.
/// Also returns how many messages all workers together may send per second.
fn prepare(client: &Client, args: &Args, cfg: &Config) -> Result<(&'static Transport, Messages, Option<f64>), Box<dyn Error>> {
    let transport = transport::find(&cfg.transport)
        .ok_or_else(|| format!("unknown transport '{}', this client may be outdated", cfg.transport))?;

    let bytes = client
        .get(format!("{}/{}", args.server, cfg.image_path))
        .send()?
        .error_for_status()?
        .bytes()?;
    let (mut pixels, w, h) = load_image(&bytes)?;

    // Move the image to its position, pixels outside of the canvas are dropped
    let (width, height) = (cfg.width.unwrap_or(u32::MAX), cfg.height.unwrap_or(u32::MAX));
    let on_canvas = |p: &[u16; 6]| {
        let x = u32::try_from(p[0] as i32 + cfg.offset_x).ok()?;
        let y = u32::try_from(p[1] as i32 + cfg.offset_y).ok()?;
        (x < width && y < height).then_some(Pixel { x, y, rgb: [p[2] as u8, p[3] as u8, p[4] as u8] })
    };
    pixels.retain(|p| on_canvas(p).is_some());

    let key = cfg.draw_key.as_deref();
    let sorted = match (cfg.section_size, key) {
        (Some(size), _) => sections::split(&mut pixels, w, h, size, (cfg.part, cfg.parts), key),
        (None, Some(key)) => pattern::sort_pixels(&mut pixels, w, h, key),
        (None, None) => Ok(()),
    };
    if let Err(e) = sorted {
        log!("Draw pattern '{}' is invalid, drawing row by row: {e}", cfg.draw_mode);
    }
    let pixels: Vec<Pixel> = pixels.iter().filter_map(on_canvas).collect();

    let messages = Messages::new(&pixels, &cfg.template, &cfg.server, cfg.port, transport.message_size)
        .map_err(|e| format!("invalid template '{}': {e}", cfg.template))?;
    if messages.len() > 0 {
        (transport.check)(messages.get(0))
            .map_err(|e| format!("protocol and server on the dashboard don't fit together: {e}"))?;
    }
    log!("Drawing {} pixels of the {w} x {h} image", pixels.len());
    // The rate counts pixels, but a message can contain many of them
    let messages_per_second = cfg.rate.map(|rate| rate.max(1) as f64 * messages.len() as f64 / pixels.len().max(1) as f64);
    Ok((transport, messages, messages_per_second))
}

fn main() {
    let args = Args::parse();
    let client = Client::new();
    // Tells several clients with the same IP apart, needed to share the sections between them
    let instance = format!("{:016x}", RandomState::new().hash_one(std::process::id()));

    let mut current: Option<Config> = None;
    // Differs from `current` while the image can't be prepared
    let mut announced: Option<Config> = None;
    status::start();
    let mut running = Arc::new(AtomicBool::new(false));

    loop {
        match fetch_config(&client, &args, &instance) {
            Err(e) => log!("Fetching the config failed: {e}"),
            Ok(cfg) if current.as_ref() == Some(&cfg) => {}
            Ok(cfg) => {
                if announced.as_ref() != Some(&cfg) {
                    log!("🔄 Neue Konfiguration erkannt");
                    cfg.print_changes(announced.as_ref());
                    announced = Some(cfg.clone());
                }
                match prepare(&client, &args, &cfg) {
                    // Keep drawing the old config and try again
                    Err(e) => log!("Preparing the image failed: {e}"),
                    Ok((transport, messages, messages_per_second)) => {
                        let workers = args.connections.max(1);
                        let per_worker = messages_per_second.map(|m| m / workers as f64);
                        running.store(false, Ordering::Relaxed);
                        running = Arc::new(AtomicBool::new(true));

                        let shared_cfg = Arc::new(cfg.clone());
                        let messages = Arc::new(messages);
                        // No pixel is on the canvas, or there are more clients than sections
                        let workers = if messages.len() == 0 {
                            log!("Nothing to draw for this client");
                            0
                        } else {
                            workers
                        };
                        status::set_workers(workers);
                        for id in 0..workers {
                            worker(id, workers, running.clone(), shared_cfg.clone(), transport, messages.clone(), per_worker);
                        }
                        current = Some(cfg);
                    }
                }
            }
        }
        thread::sleep(CONFIG_INTERVAL);
    }
}
