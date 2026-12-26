use std::io::{Write, BufWriter};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::thread;
use std::time::{Duration, Instant};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::hash::{Hash, Hasher};

use clap::Parser;
use reqwest::blocking::Client;
use serde::Deserialize;
use image::io::Reader as ImageReader;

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

    #[arg(short, long, default_value_t = 1)]
    connections: usize,
}

//
// ================= CONFIG =================
//
#[derive(Debug, Deserialize, Clone, Hash)]
struct Config {
    draw_mode: String,
    image_path: String,
    offset_x: i32,
    offset_y: i32,
    port: u16,
    server: String,
    // Changes on every upload, even when image_path stays the same
    // (uploads are always saved as pixelimg.<ext>), so it must be part of the hash.
    last_update: Option<String>,
}

//
// ================= IMAGE LOADING =================
//
fn load_image(path: &Path) -> Vec<[u16; 6]> {
    let img = ImageReader::open(path)
        .expect("Failed to open image")
        .with_guessed_format()
        .expect("Failed to guess image format")
        .decode()
        .expect("Failed to decode image")
        .to_rgba8();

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

    out
}

//
// ================= WORKER =================
//
fn worker(
    id: usize,
    running: Arc<AtomicBool>,
    cfg: Arc<Config>,
    pixels: Arc<Vec<[u16; 6]>>,
) {
    thread::spawn(move || {
        println!("[Worker {id}] started");

        let addr = format!("{}:{}", cfg.server, cfg.port);

        while running.load(Ordering::Relaxed) {
            let stream = match TcpStream::connect(&addr) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[Worker {id}] connect failed: {e}");
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }
            };

            let mut writer = BufWriter::with_capacity(64 * 1024, stream);

            for chunk in pixels.chunks(512) {
                if !running.load(Ordering::Relaxed) {
                    break;
                }

                for px in chunk {
                    let _ = write!(
                        writer,
                        "PX {} {} {:02x}{:02x}{:02x}\n",
                        px[0] as i32 + cfg.offset_x,
                        px[1] as i32 + cfg.offset_y,
                        px[2],
                        px[3],
                        px[4]
                    );
                }

                let _ = writer.flush();
            }
        }

        println!("[Worker {id}] stopped");
    });
}

//
// ================= MAIN =================
//
fn main() {
    let args = Args::parse();
    let client = Client::new();

    let config_url = format!("{}/get_config", args.server);
    let mut last_hash = 0u64;
    let mut last_fetch = Instant::now();

    let mut running_flag = Arc::new(AtomicBool::new(false));

    loop {
        if last_fetch.elapsed() < Duration::from_secs(15) {
            thread::sleep(Duration::from_millis(100));
            continue;
        }

        let cfg_text = match client
            .get(&config_url)
            .header("X-API-Token", &args.token)
            .send()
            .and_then(|r| r.text())
        {
            Ok(t) => t,
            Err(_) => continue,
        };

        let cfg: Config = match serde_json::from_str(&cfg_text) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        cfg.hash(&mut hasher);
        let hash = hasher.finish();

        if hash == last_hash {
            last_fetch = Instant::now();
            continue;
        }

        println!("🔄 Neue Konfiguration erkannt");

        let img_url = format!("{}/{}", args.server, cfg.image_path);
        let img_path = PathBuf::from("image.tmp");

        let mut resp = client.get(&img_url).send().unwrap();
        let mut file = std::fs::File::create(&img_path).unwrap();
        std::io::copy(&mut resp, &mut file).unwrap();

        let pixels = Arc::new(load_image(&img_path));

        running_flag.store(false, Ordering::Relaxed);
        thread::sleep(Duration::from_millis(200));

        let new_flag = Arc::new(AtomicBool::new(true));
        for i in 0..args.connections {
            worker(i, new_flag.clone(), Arc::new(cfg.clone()), pixels.clone());
        }

        running_flag = new_flag;
        last_hash = hash;
    }
}
