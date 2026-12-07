use flate2::read::GzDecoder;
use image::{Rgba, RgbaImage};
use std::io::Read;
use std::path::Path;

/// Lightweight Paint.NET (.pdn) reader.
/// Can load either layer 0 (the background) or composite all layers into an RgbaImage!
pub fn load_pdn_image(path: &Path, composite_all_layers: bool) -> Result<RgbaImage, String> {
    let data = std::fs::read(path).map_err(|e| format!("Failed to read PDN: {e}"))?;
    if data.len() < 16 || &data[0..4] != b"PDN3" {
        return Err("Not a valid PDN3 Paint.NET file".to_string());
    }

    let xml_len = (data[4] as usize) | ((data[5] as usize) << 8) | ((data[6] as usize) << 16);
    if 7 + xml_len >= data.len() {
        return Err("Corrupted PDN XML header".to_string());
    }
    let xml = std::str::from_utf8(&data[7..7 + xml_len])
        .map_err(|_| "Invalid UTF-8 in PDN header".to_string())?;

    let width = parse_xml_attr_u32(xml, "width").ok_or("Missing width in PDN header")?;
    let height = parse_xml_attr_u32(xml, "height").ok_or("Missing height in PDN header")?;
    let num_layers = parse_xml_attr_u32(xml, "layers").unwrap_or(1).max(1) as usize;

    let search_start = 7 + xml_len + 2;
    let gz_magic = [0x1f_u8, 0x8b, 0x08];
    let gz_pos = data[search_start..]
        .windows(3)
        .position(|w| w == gz_magic)
        .map(|p| search_start + p)
        .ok_or("Could not locate compressed layer stream in PDN")?;

    if gz_pos < 13 {
        return Err("Invalid PDN layer offset".to_string());
    }
    let mut cur = gz_pos - 13;
    let total_bytes = (width as usize) * (height as usize) * 4;

    let layers_to_read = if composite_all_layers { num_layers } else { 1 };
    let mut out = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]));

    for li in 0..layers_to_read {
        if cur >= data.len() {
            break;
        }
        let fmt = data[cur];
        cur += 1;
        let mut buf = vec![0u8; total_bytes];

        if fmt == 0 {
            if cur + 4 > data.len() {
                break;
            }
            let chunk_size =
                u32::from_be_bytes([data[cur], data[cur + 1], data[cur + 2], data[cur + 3]])
                    as usize;
            cur += 4;
            if chunk_size == 0 {
                return Err("Invalid PDN chunk_size 0".to_string());
            }
            let num_chunks = (total_bytes + chunk_size - 1) / chunk_size;
            for _ in 0..num_chunks {
                if cur + 8 > data.len() {
                    break;
                }
                let chunk_num =
                    u32::from_be_bytes([data[cur], data[cur + 1], data[cur + 2], data[cur + 3]])
                        as usize;
                let comp_len = u32::from_be_bytes([
                    data[cur + 4],
                    data[cur + 5],
                    data[cur + 6],
                    data[cur + 7],
                ]) as usize;
                cur += 8;
                if cur + comp_len > data.len() {
                    break;
                }
                let mut decoder = GzDecoder::new(&data[cur..cur + comp_len]);
                let mut raw = Vec::with_capacity(chunk_size);
                decoder
                    .read_to_end(&mut raw)
                    .map_err(|e| format!("Failed decompressing PDN layer {li}: {e}"))?;
                cur += comp_len;

                let offset = chunk_num * chunk_size;
                let copy_len = raw.len().min(total_bytes.saturating_sub(offset));
                buf[offset..offset + copy_len].copy_from_slice(&raw[..copy_len]);
            }
        } else if fmt == 1 {
            if cur + total_bytes > data.len() {
                break;
            }
            buf.copy_from_slice(&data[cur..cur + total_bytes]);
            cur += total_bytes;
        } else {
            break;
        }

        // Composite BGRA layer onto output RGBA
        let dst = out.as_mut();
        for i in (0..total_bytes).step_by(4) {
            let sb = buf[i];
            let sg = buf[i + 1];
            let sr = buf[i + 2];
            let sa = buf[i + 3];
            if sa == 0 {
                continue;
            }
            if li == 0 || sa == 255 {
                dst[i] = sr;
                dst[i + 1] = sg;
                dst[i + 2] = sb;
                dst[i + 3] = sa;
            } else {
                let a = sa as f32 / 255.0;
                let inv = 1.0 - a;
                let da = dst[i + 3] as f32 / 255.0;
                let out_a = a + da * inv;
                if out_a > 1e-5 {
                    dst[i] = ((sr as f32 * a + dst[i] as f32 * da * inv) / out_a) as u8;
                    dst[i + 1] = ((sg as f32 * a + dst[i + 1] as f32 * da * inv) / out_a) as u8;
                    dst[i + 2] = ((sb as f32 * a + dst[i + 2] as f32 * da * inv) / out_a) as u8;
                    dst[i + 3] = (out_a * 255.0).min(255.0) as u8;
                }
            }
        }
    }

    Ok(out)
}

fn parse_xml_attr_u32(xml: &str, attr: &str) -> Option<u32> {
    let needle = format!("{attr}=\"");
    let start = xml.find(&needle)? + needle.len();
    let end = xml[start..].find('"')? + start;
    xml[start..end].parse::<u32>().ok()
}

pub fn load_background_image(path: &Path) -> Result<RgbaImage, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    if ext.as_deref() == Some("pdn") {
        // Layer 0 in Paint.NET thumbnails is the clean background (without old text/frame layers)
        return load_pdn_image(path, false);
    }
    let img = image::open(path).map_err(|e| format!("Failed to open image: {e}"))?;
    Ok(img.to_rgba8())
}

pub fn load_overlay_image(path: &Path) -> Result<RgbaImage, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    if ext.as_deref() == Some("pdn") {
        return load_pdn_image(path, true);
    }
    let img = image::open(path).map_err(|e| format!("Failed to open image: {e}"))?;
    Ok(img.to_rgba8())
}
