//! Splits the image into square sections. They are drawn one after another,
//! optionally shared between several clients.

use crate::pattern::sort_pixels;

type Px = [u16; 6];

/// Groups the pixels by section and sorts each section by the pattern formula `key`.
/// Only every `parts`-th section, starting with `part`, is kept.
/// If the formula is invalid, the sections are drawn row by row and the error is returned.
pub fn split(
    pixels: &mut Vec<Px>,
    w: u32,
    h: u32,
    size: u32,
    (part, parts): (usize, usize),
    key: Option<&str>,
) -> Result<(), fasteval::Error> {
    let size = size.max(1);
    let section = |p: &Px| (p[1] as u32 / size, p[0] as u32 / size);
    pixels.sort_by_key(section); // Stable, so the pixels stay in row order inside of a section

    let mut result = Ok(());
    let mut out = Vec::with_capacity(pixels.len() / parts.max(1));

    // Empty sections don't exist here, so every client gets about the same amount of work
    for group in pixels.chunk_by(|a, b| section(a) == section(b)).skip(part).step_by(parts.max(1)) {
        let (row, column) = section(&group[0]);
        let (left, top) = (column * size, row * size);

        // The formula sees the section as if it was the whole image
        let mut local: Vec<Px> = group.to_vec();
        for p in &mut local {
            p[0] -= left as u16;
            p[1] -= top as u16;
        }
        if let (Some(key), Ok(())) = (key, &result) {
            result = sort_pixels(&mut local, size.min(w - left), size.min(h - top), key);
        }
        out.extend(local.into_iter().map(|mut p| {
            p[0] += left as u16;
            p[1] += top as u16;
            p
        }));
    }

    *pixels = out;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: u16, h: u16) -> Vec<Px> {
        (0..h).flat_map(|y| (0..w).map(move |x| [x, y, 0, 0, 0, 255])).collect()
    }

    fn draw(w: u16, h: u16, size: u32, part: (usize, usize), key: &str) -> Vec<(u16, u16)> {
        let mut pixels = image(w, h);
        split(&mut pixels, w as u32, h as u32, size, part, Some(key)).unwrap();
        pixels.iter().map(|p| (p[0], p[1])).collect()
    }

    #[test]
    fn draws_section_by_section_with_the_pattern_inside() {
        // Columns inside of 2x2 sections, the last section is cut off
        assert_eq!(
            draw(3, 2, 2, (0, 1), "x*h + y"),
            [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)]
        );
        assert_eq!(draw(4, 2, 2, (0, 1), "0-x")[..4], [(1, 0), (1, 1), (0, 0), (0, 1)]);
    }

    #[test]
    fn clients_share_the_image_without_gaps_or_overlap() {
        let mut all = Vec::new();
        for part in 0..3 {
            let own = draw(50, 40, 8, (part, 3), "rand()");
            assert!(own.len() > 500, "{}", own.len());
            all.extend(own);
        }
        all.sort_by_key(|&(x, y)| (y, x));
        let expected: Vec<_> = image(50, 40).iter().map(|p| (p[0], p[1])).collect();
        assert_eq!(all, expected);
    }

    #[test]
    fn more_clients_than_sections_leaves_nothing_to_draw() {
        assert!(draw(4, 4, 8, (1, 2), "x").is_empty());
    }

    #[test]
    fn invalid_formula_keeps_all_pixels() {
        let mut pixels = image(20, 20);
        assert!(split(&mut pixels, 20, 20, 8, (0, 1), Some("foo")).is_err());
        assert_eq!(pixels.len(), 400);
    }
}
