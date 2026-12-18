//! An invisible mark in the pixels of every picture GreenCube makes, beside
//! the AI-made note in the file's metadata (`image_gen::mark_as_ai_made`):
//! metadata is gone the moment a picture is screenshotted or re-saved by most
//! apps, the pixels are not. The EU AI Act (art 50(2)) asks for generated
//! pictures to be marked in a machine-readable way that is robust "as far as
//! technically feasible"; the code of practice expects more than one layer.
//!
//! How: the picture is cut into 8x8 blocks, as JPEG does. In each block two
//! mid-frequency DCT coefficients of the brightness carry one bit of a fixed
//! 64-bit pattern, by quantisation index modulation (the coefficient moved to
//! the nearest multiple of STEP that encodes the bit). The same change is
//! added to red, green and blue, so colours stay; at most a few levels per
//! pixel, which no eye sees. Reading: the share of blocks whose coefficients
//! say the pattern's bit. Unmarked pictures land near one half; marked ones
//! near one, and well above the threshold after a JPEG re-save.
//!
//! What it does not survive: cropping or resizing (the 8x8 grid moves). Those
//! are what the metadata, the app's own record of what it made, and honest
//! wording are for.

const STEP: f32 = 26.0;
/// The coefficients that carry the bit, (row, column) inside the 8x8 block:
/// low enough to survive JPEG's quantisation, high enough not to show.
const SLOTS: [(usize, usize); 2] = [(2, 3), (3, 2)];
/// A picture reads as marked when this share of its blocks agrees.
const MARKED_AT: f32 = 0.70;
/// The fewest blocks worth reading (a 64x64 picture).
const MIN_BLOCKS: usize = 64;

/// The fixed pattern, block by block: GreenCube's, from a fixed seed.
fn pattern_bit(block: usize) -> bool {
    let mut x: u64 = 0x4752_4545_4e43_5542 ^ (block as u64 % 64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x & 1 == 1
}

fn basis(u: usize, x: usize) -> f32 {
    let c = if u == 0 { (1.0f32 / 8.0).sqrt() } else { (2.0f32 / 8.0).sqrt() };
    c * (((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI) / 16.0).cos()
}

/// One coefficient of a block of brightness values.
fn coefficient(block: &[[f32; 8]; 8], u: usize, v: usize) -> f32 {
    let mut sum = 0.0;
    for (y, row) in block.iter().enumerate() {
        for (x, value) in row.iter().enumerate() {
            sum += value * basis(u, y) * basis(v, x);
        }
    }
    sum
}

/// The nearest value to `c` that says `bit`.
fn quantised(c: f32, bit: bool) -> f32 {
    let offset = if bit { STEP / 2.0 } else { 0.0 };
    ((c - offset) / STEP).round() * STEP + offset
}

fn says(c: f32) -> bool {
    (quantised(c, true) - c).abs() < (quantised(c, false) - c).abs()
}

/// Pixels as rows of [r, g, b] (alpha, if any, untouched by the caller).
pub struct Pixels<'a> {
    pub data: &'a mut [u8],
    pub width: usize,
    pub height: usize,
    /// Bytes per pixel: 3 (RGB) or 4 (RGBA).
    pub channels: usize,
}

fn brightness_block(p: &Pixels, bx: usize, by: usize) -> [[f32; 8]; 8] {
    let mut block = [[0.0f32; 8]; 8];
    for (y, row) in block.iter_mut().enumerate() {
        for (x, value) in row.iter_mut().enumerate() {
            let at = ((by * 8 + y) * p.width + bx * 8 + x) * p.channels;
            let (r, g, b) = (p.data[at] as f32, p.data[at + 1] as f32, p.data[at + 2] as f32);
            *value = 0.299 * r + 0.587 * g + 0.114 * b;
        }
    }
    block
}

/// Put the mark in. Blocks at the right and bottom edge that are not whole are left alone.
pub fn embed(p: &mut Pixels) {
    let (cols, rows) = (p.width / 8, p.height / 8);
    for by in 0..rows {
        for bx in 0..cols {
            let bit = pattern_bit(by * cols + bx);
            let block = brightness_block(p, bx, by);
            let mut change = [[0.0f32; 8]; 8];
            for &(u, v) in &SLOTS {
                let c = coefficient(&block, u, v);
                let d = quantised(c, bit) - c;
                for (y, row) in change.iter_mut().enumerate() {
                    for (x, value) in row.iter_mut().enumerate() {
                        *value += d * basis(u, y) * basis(v, x);
                    }
                }
            }
            for (y, row) in change.iter().enumerate() {
                for (x, d) in row.iter().enumerate() {
                    let at = ((by * 8 + y) * p.width + bx * 8 + x) * p.channels;
                    for k in 0..3 {
                        p.data[at + k] = (p.data[at + k] as f32 + d).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
}

/// The share of blocks that carry GreenCube's pattern (about 0.5 for a picture
/// without it), or None when the picture is too small to say.
pub fn agreement(p: &Pixels) -> Option<f32> {
    let (cols, rows) = (p.width / 8, p.height / 8);
    if cols * rows < MIN_BLOCKS {
        return None;
    }
    let mut agree = 0usize;
    let mut total = 0usize;
    for by in 0..rows {
        for bx in 0..cols {
            let bit = pattern_bit(by * cols + bx);
            let block = brightness_block(p, bx, by);
            for &(u, v) in &SLOTS {
                total += 1;
                agree += (says(coefficient(&block, u, v)) == bit) as usize;
            }
        }
    }
    Some(agree as f32 / total as f32)
}

pub fn is_marked(p: &Pixels) -> bool {
    agreement(p).is_some_and(|share| share >= MARKED_AT)
}

/// Mark a PNG file in place (8-bit RGB or RGBA; anything else is left as it is).
pub fn mark_png(path: &std::path::Path) -> Result<(), String> {
    let (mut data, info) = read_png(path)?;
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => return Err(format!("not an RGB picture ({other:?})")),
    };
    embed(&mut Pixels { data: &mut data, width: info.width as usize, height: info.height as usize, channels });
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), info.width, info.height);
    encoder.set_color(info.color_type);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&data).map_err(|e| e.to_string())
}

/// Whether a PNG file carries the mark (for tests and a future "was this made here?" check).
pub fn png_is_marked(path: &std::path::Path) -> Result<Option<f32>, String> {
    let (mut data, info) = read_png(path)?;
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        _ => return Ok(None),
    };
    Ok(agreement(&Pixels { data: &mut data, width: info.width as usize, height: info.height as usize, channels }))
}

fn read_png(path: &std::path::Path) -> Result<(Vec<u8>, png::OutputInfo), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
    data.truncate(info.buffer_size());
    if info.bit_depth != png::BitDepth::Eight {
        return Err("not an 8-bit picture".to_string());
    }
    Ok((data, info))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture with smooth areas, edges and texture, like a real one.
    fn picture(width: usize, height: usize) -> Vec<u8> {
        let mut data = vec![0u8; width * height * 3];
        let mut noise: u32 = 12345;
        for y in 0..height {
            for x in 0..width {
                noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let grain = ((noise >> 16) % 24) as f32 - 12.0;
                let base = if (x / 40 + y / 30) % 2 == 0 { 60.0 } else { 190.0 };
                let at = (y * width + x) * 3;
                data[at] = (base + x as f32 * 0.2 + grain).clamp(0.0, 255.0) as u8;
                data[at + 1] = (base * 0.8 + y as f32 * 0.3 + grain).clamp(0.0, 255.0) as u8;
                data[at + 2] = (255.0 - base + grain).clamp(0.0, 255.0) as u8;
            }
        }
        data
    }

    fn psnr(a: &[u8], b: &[u8]) -> f64 {
        let mse = a.iter().zip(b).map(|(x, y)| (*x as f64 - *y as f64).powi(2)).sum::<f64>() / a.len() as f64;
        10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
    }

    #[test]
    fn a_marked_picture_reads_as_marked_and_looks_the_same() {
        let (w, h) = (256, 192);
        let original = picture(w, h);
        let mut marked = original.clone();
        embed(&mut Pixels { data: &mut marked, width: w, height: h, channels: 3 });
        let quality = psnr(&original, &marked);
        assert!(quality > 40.0, "visible: PSNR {quality:.1} dB");
        let mut plain = original.clone();
        let unmarked = agreement(&Pixels { data: &mut plain, width: w, height: h, channels: 3 }).unwrap();
        let mut again = marked.clone();
        let share = agreement(&Pixels { data: &mut again, width: w, height: h, channels: 3 }).unwrap();
        assert!(share > 0.95, "marked read {share}");
        assert!(unmarked < 0.62, "unmarked read {unmarked}");
        // Light noise on every pixel (a re-save, a filter) does not wash it out.
        let mut noisy = marked.clone();
        let mut n: u32 = 7;
        for v in noisy.iter_mut() {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
            *v = (*v as i32 + ((n >> 16) % 7) as i32 - 3).clamp(0, 255) as u8;
        }
        assert!(is_marked(&Pixels { data: &mut noisy, width: w, height: h, channels: 3 }));
        // Too small to say.
        let mut tiny = picture(32, 32);
        assert_eq!(agreement(&Pixels { data: &mut tiny, width: 32, height: 32, channels: 3 }), None);
    }
}
