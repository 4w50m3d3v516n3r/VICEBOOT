//! Animated PNG from VICE's pictures (ADR 0080, D3). Every picture after the first keeps only the
//! rectangle that changed, drawn over the one before: C64 programs change little from picture to
//! picture, so the files stay small.

use std::path::Path;

/// One picture: RGB, 3 bytes a dot.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// The rectangle (x, y, w, h) in which `b` differs from `a`; `None` if they are the same.
pub fn changed(a: &Frame, b: &Frame) -> Option<(u32, u32, u32, u32)> {
    let w = a.width as usize;
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, (p, q)) in a.rgb.chunks(3).zip(b.rgb.chunks(3)).enumerate() {
        if p != q {
            let (x, y) = (i % w, i / w);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    (x0 != usize::MAX).then(|| (x0 as u32, y0 as u32, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32))
}

/// Writes `frames` (all of the same size) as an APNG that repeats forever, each shown `delay`
/// (numerator, denominator) seconds. Pictures equal to the one before make the one before last
/// longer.
pub fn write(path: &Path, frames: &[Frame], delay: (u16, u16)) -> Result<(), String> {
    let first = frames.first().ok_or("no pictures")?;
    if frames.iter().any(|f| (f.width, f.height) != (first.width, first.height)) {
        return Err("pictures of different sizes".into());
    }
    // (picture, how many delays it stays).
    let mut kept: Vec<(usize, u16)> = Vec::new();
    for i in 0..frames.len() {
        match kept.last_mut() {
            Some((k, n)) if changed(&frames[*k], &frames[i]).is_none() && *n < u16::MAX / delay.0.max(1) => *n += 1,
            _ => kept.push((i, 1)),
        }
    }
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), first.width, first.height);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::High);
    let err = |e: png::EncodingError| e.to_string();
    e.set_animated(kept.len() as u32, 0).map_err(err)?;
    let mut w = e.write_header().map_err(err)?;
    let mut prev: Option<usize> = None;
    for (i, times) in &kept {
        let f = &frames[*i];
        w.set_frame_delay(delay.0 * times, delay.1).map_err(err)?;
        w.set_dispose_op(png::DisposeOp::None).map_err(err)?;
        w.set_blend_op(png::BlendOp::Source).map_err(err)?;
        let (x, y, cw, ch) = match prev {
            None => (0, 0, f.width, f.height),
            // Different by `kept`'s rule.
            Some(p) => changed(&frames[p], f).unwrap_or((0, 0, 1, 1)),
        };
        // The png crate checks the position against the size and the other way round.
        w.reset_frame_position().map_err(err)?;
        w.set_frame_dimension(cw, ch).map_err(err)?;
        w.set_frame_position(x, y).map_err(err)?;
        let mut part = Vec::with_capacity((cw * ch * 3) as usize);
        for row in y..y + ch {
            let at = ((row * f.width + x) * 3) as usize;
            part.extend_from_slice(&f.rgb[at..at + (cw * 3) as usize]);
        }
        w.write_image_data(&part).map_err(err)?;
        prev = Some(*i);
    }
    w.finish().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(dot: Option<(u32, u32)>) -> Frame {
        let mut rgb = vec![0u8; 8 * 6 * 3];
        if let Some((x, y)) = dot {
            rgb[((y * 8 + x) * 3) as usize] = 255;
        }
        Frame { width: 8, height: 6, rgb }
    }

    #[test]
    fn only_what_changed_and_equal_pictures_merged() {
        assert_eq!(changed(&frame(None), &frame(None)), None);
        assert_eq!(changed(&frame(Some((2, 1))), &frame(Some((5, 4)))), Some((2, 1, 4, 4)));
        let dir = std::env::temp_dir().join(format!("apng-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.png");
        let frames = [frame(None), frame(Some((2, 1))), frame(Some((2, 1))), frame(Some((5, 4)))];
        write(&path, &frames, (2, 50)).unwrap();
        // Read back: 3 pictures, the second twice as long, the last one 4 × 4 at (2, 1).
        let mut d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap())).read_info().unwrap();
        assert_eq!(d.info().animation_control.unwrap().num_frames, 3);
        let mut buf = vec![0; d.output_buffer_size().unwrap()];
        let mut seen = Vec::new();
        while let Ok(_) = d.next_frame(&mut buf) {
            let fc = d.info().frame_control.unwrap();
            seen.push((fc.x_offset, fc.y_offset, fc.width, fc.height, fc.delay_num));
        }
        assert_eq!(seen, [(0, 0, 8, 6, 2), (2, 1, 1, 1, 4), (2, 1, 4, 4, 2)]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
