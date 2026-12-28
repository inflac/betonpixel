//! Draw patterns: the server sends a formula that gives every pixel a number,
//! the pixels are drawn in ascending order. See server/patterns/ for examples.

use fasteval::{Compiler, Evaler};

/// Sorts the pixels by the formula `key`. On error the order stays unchanged.
pub fn sort_pixels(pixels: &mut Vec<[u16; 6]>, w: u32, h: u32, key: &str) -> Result<(), fasteval::Error> {
    let mut slab = fasteval::Slab::new();
    let formula = fasteval::Parser::new()
        .parse(key, &mut slab.ps)?
        .from(&slab.ps)
        .compile(&slab.ps, &mut slab.cs);

    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut keyed = Vec::with_capacity(pixels.len());

    for px in pixels.iter() {
        let mut variables = |name: &str, args: Vec<f64>| -> Option<f64> {
            match (name, args.as_slice()) {
                ("x", []) => Some(px[0] as f64),
                ("y", []) => Some(px[1] as f64),
                ("w", []) => Some(w as f64),
                ("h", []) => Some(h as f64),
                ("sqrt", [a]) => Some(a.sqrt()),
                ("atan2", [a, b]) => Some(a.atan2(*b)),
                ("hypot", [a, b]) => Some(a.hypot(*b)),
                ("rand", []) => {
                    // xorshift64
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    Some((seed >> 11) as f64 / (1u64 << 53) as f64)
                }
                _ => None,
            }
        };
        keyed.push((formula.eval(&slab, &mut variables)?, *px));
    }

    // Stable sort: pixels with the same number stay in row order
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
    *pixels = keyed.into_iter().map(|(_, px)| px).collect();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: u16, h: u16) -> Vec<[u16; 6]> {
        (0..h).flat_map(|y| (0..w).map(move |x| [x, y, 0, 0, 0, 255])).collect()
    }

    fn order(key: &str) -> Vec<(u16, u16)> {
        let mut pixels = image(3, 2);
        sort_pixels(&mut pixels, 3, 2, key).unwrap();
        pixels.iter().map(|p| (p[0], p[1])).collect()
    }

    #[test]
    fn sorts_by_key_and_keeps_row_order_for_equal_keys() {
        assert_eq!(order("x*h + y"), [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)]);
        assert_eq!(order("x + y"), [(0, 0), (1, 0), (0, 1), (2, 0), (1, 1), (2, 1)]);
    }

    #[test]
    fn invalid_formula_keeps_the_order() {
        for key in ["", "x +", "foo + 1"] {
            let mut pixels = image(3, 2);
            assert!(sort_pixels(&mut pixels, 3, 2, key).is_err(), "{key}");
            assert_eq!(pixels, image(3, 2));
        }
    }

    /// Checks every pattern in server/patterns, so new ones can be tested with `cargo test`.
    #[test]
    fn all_server_patterns_are_valid() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../server/patterns");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().map_or(true, |e| e != "json") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let json: serde_json::Value = serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(json["name"].is_string(), "{}: \"name\" is missing", path.display());
            let key = json["key"].as_str().unwrap_or_else(|| panic!("{}: \"key\" is missing", path.display()));

            let mut pixels = image(40, 30);
            sort_pixels(&mut pixels, 40, 30, key).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            pixels.sort_by_key(|p| (p[1], p[0]));
            assert_eq!(pixels, image(40, 30), "{}", path.display());
        }
    }
}
