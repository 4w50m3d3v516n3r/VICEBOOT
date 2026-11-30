//! Screenshot checks against the test pattern (shared/testpattern).
//!
//! "Golden image with tolerance" (SPEC §4), resolution independent: the golden
//! image is `testpattern::color_at`, compared at its probe points with a
//! per-channel tolerance. The screenshot must also have exactly the size that
//! the kernel reported for its framebuffer.

use std::path::Path;

use testpattern::Rgb;

use crate::util::R;

pub struct Image {
    pub width: u32,
    pub height: u32,
    rgb: Vec<u8>,
}

impl Image {
    pub fn load_png(path: &Path) -> R<Image> {
        let f = std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        let mut dec = png::Decoder::new(std::io::BufReader::new(f));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().map_err(|e| format!("{}: {e}", path.display()))?;
        let mut buf = vec![0; reader.output_buffer_size().ok_or("PNG too large")?];
        let info = reader.next_frame(&mut buf).map_err(|e| format!("{}: {e}", path.display()))?;
        let ch = match info.color_type {
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            png::ColorType::Grayscale => 1,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Indexed => return Err("indexed PNG after EXPAND".into()),
        };
        let mut rgb = Vec::with_capacity((info.width * info.height * 3) as usize);
        for px in buf[..info.buffer_size()].chunks_exact(ch) {
            match ch {
                1 | 2 => rgb.extend_from_slice(&[px[0], px[0], px[0]]),
                _ => rgb.extend_from_slice(&px[..3]),
            }
        }
        Ok(Image { width: info.width, height: info.height, rgb })
    }

    pub fn at(&self, x: u32, y: u32) -> Rgb {
        let i = ((y * self.width + x) * 3) as usize;
        Rgb(self.rgb[i], self.rgb[i + 1], self.rgb[i + 2])
    }
}

/// Size the kernel reported for framebuffer 0 (`boot.fb0: 1280x800 pitch=...`).
pub fn fb0_size(log: &str) -> Option<(u32, u32)> {
    let line = log.lines().find_map(|l| l.strip_prefix("boot.fb0: "))?;
    let dims = line.split_whitespace().next()?;
    let (w, h) = dims.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// Check a debug-mode screenshot: the on-screen log is visible (console-coloured
/// text in the top lines on console background) and the test pattern is not.
pub fn check_debug_console(png: &Path, log: &str) -> R<String> {
    let img = Image::load_png(png)?;
    let (fw, fh) = fb0_size(log).ok_or("kernel reported no framebuffer (no `boot.fb0:` line)")?;
    if (img.width, img.height) != (fw, fh) {
        return Err(format!("screenshot is {}x{}, kernel framebuffer is {fw}x{fh}", img.width, img.height));
    }
    let (mut text, mut bg, mut other) = (0u32, 0u32, 0u32);
    for y in 0..fh.min(200) {
        for x in 0..fw {
            let c = img.at(x, y);
            if testpattern::close(c, testpattern::CONSOLE_FG) {
                text += 1;
            } else if testpattern::close(c, testpattern::CONSOLE_BG) {
                bg += 1;
            } else {
                other += 1;
            }
        }
    }
    // Text covers a few percent of the area; nothing but the two console colours may appear.
    if text < 2000 || other > 0 || bg < text {
        return Err(format!("no on-screen log visible (text px {text}, background px {bg}, other px {other})"));
    }
    Ok(format!("on-screen log visible ({text} text px), {fw}x{fh}"))
}

/// Check a screenshot against the test pattern. Ok(summary) or Err(what's wrong).
pub fn check_test_pattern(png: &Path, log: &str) -> R<String> {
    let img = Image::load_png(png)?;
    let (fw, fh) = fb0_size(log).ok_or("kernel reported no framebuffer (no `boot.fb0:` line)")?;
    if (img.width, img.height) != (fw, fh) {
        return Err(format!("screenshot is {}x{}, kernel framebuffer is {fw}x{fh}", img.width, img.height));
    }
    let mut pts = vec![(0, 0, testpattern::BLACK); 512];
    let n = testpattern::sample_points(fw, fh, &mut pts);
    let bad: Vec<String> = pts[..n]
        .iter()
        .filter(|&&(x, y, want)| !testpattern::close(img.at(x, y), want))
        .take(5)
        .map(|&(x, y, want)| format!("({x},{y}) got {:?} want {want:?}", img.at(x, y)))
        .collect();
    if bad.is_empty() {
        Ok(format!("pattern ok at {n} points, {fw}x{fh}"))
    } else {
        Err(format!("pattern mismatch: {}", bad.join(", ")))
    }
}
