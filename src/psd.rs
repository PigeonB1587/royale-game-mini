//! RGB/8 PSD v1 with raw planar channels and Unicode layer names.
use std::io::{self, Write};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub(crate) struct Layer {
    pub name: String,
    pub bounds: Rect,
    pub rgba: Vec<u8>,
    pub blend: [u8; 4],
}

impl Layer {
    pub fn crop(name: String, blend: [u8; 4], w: u32, h: u32, rgba: &[u8]) -> Option<Self> {
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        for (y, row) in rgba.chunks_exact(w as usize * 4).enumerate() {
            if let Some(start) = row.as_chunks::<4>().0.iter().position(|p| p[3] != 0) {
                let end = row
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .rposition(|p| p[3] != 0)
                    .unwrap();
                left = left.min(start as u32);
                right = right.max(end as u32 + 1);
                top = top.min(y as u32);
                bottom = y as u32 + 1;
            }
        }
        if bottom == 0 {
            return None;
        }
        let mut pixels = Vec::with_capacity(((right - left) * (bottom - top) * 4) as usize);
        for y in top..bottom {
            pixels.extend_from_slice(
                &rgba[((y * w + left) * 4) as usize..((y * w + right) * 4) as usize],
            );
        }
        Some(Self {
            name,
            bounds: Rect {
                x: left,
                y: top,
                width: right - left,
                height: bottom - top,
            },
            rgba: pixels,
            blend,
        })
    }
}

pub(crate) fn write(
    mut out: impl Write,
    w: u32,
    h: u32,
    merged: &[u8],
    layers: &[Layer], // bottom to top, in stage draw order
) -> io::Result<()> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "PSD exceeds format limits");
    let count = i16::try_from(layers.len()).map_err(|_| invalid())?;
    let alpha = merged
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[3] != 255);
    // PSD stores layers bottom to top, with channel data in record order.
    let mut records = Vec::new();
    let mut channel_bytes = 0u64;
    for layer in layers {
        let r = layer.bounds;
        for n in [r.y, r.x, r.y + r.height, r.x + r.width] {
            records.extend(n.to_be_bytes());
        }
        records.extend(4u16.to_be_bytes());
        let len = u32::try_from(layer.rgba.len() / 4 + 2).map_err(|_| invalid())?;
        for id in [0i16, 1, 2, -1] {
            records.extend(id.to_be_bytes());
            records.extend(len.to_be_bytes());
        }
        channel_bytes += u64::from(len) * 4;
        records.extend(b"8BIM");
        records.extend(layer.blend);
        records.extend([255, 0, 0, 0]); // opacity, clipping, flags, filler
        let mut extra = vec![0; 8]; // no layer mask or blending ranges
        let ascii: Vec<u8> = layer
            .name
            .chars()
            .take(255)
            .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
            .collect();
        extra.push(ascii.len() as u8);
        extra.extend(ascii);
        extra.resize(extra.len().next_multiple_of(4), 0);
        let unicode: Vec<u16> = layer.name.encode_utf16().collect();
        extra.extend(b"8BIMluni");
        extra.extend((4 + unicode.len() as u32 * 2).to_be_bytes());
        extra.extend((unicode.len() as u32).to_be_bytes());
        for unit in unicode {
            extra.extend(unit.to_be_bytes());
        }
        records.extend((extra.len() as u32).to_be_bytes());
        records.extend(extra);
    }
    let size = 2 + records.len() as u64 + channel_bytes;
    let padded = u32::try_from(size.next_multiple_of(2)).map_err(|_| invalid())?;
    let section = padded.checked_add(8).ok_or_else(invalid)?;
    out.write_all(b"8BPS\0\x01\0\0\0\0\0\0")?;
    out.write_all(&(if alpha { 4u16 } else { 3 }).to_be_bytes())?;
    out.write_all(&h.to_be_bytes())?;
    out.write_all(&w.to_be_bytes())?;
    out.write_all(&[0, 8, 0, 3])?; // depth and RGB mode
    out.write_all(&[0; 8])?; // empty mode data and image resources
    out.write_all(&section.to_be_bytes())?;
    out.write_all(&padded.to_be_bytes())?;
    out.write_all(&(if alpha { -count } else { count }).to_be_bytes())?;
    out.write_all(&records)?;
    let mut plane = Vec::new();
    for layer in layers {
        for c in 0..4 {
            out.write_all(&[0; 2])?; // raw channel
            plane.clear();
            plane.extend(layer.rgba.as_chunks::<4>().0.iter().map(|p| p[c]));
            out.write_all(&plane)?;
        }
    }
    if !size.is_multiple_of(2) {
        out.write_all(&[0])?;
    }
    out.write_all(&[0; 4])?; // no global layer mask
    out.write_all(&[0; 2])?; // raw composite
    for c in 0..if alpha { 4 } else { 3 } {
        plane.clear();
        plane.extend(merged.as_chunks::<4>().0.iter().map(|p| {
            if alpha && c < 3 {
                // PSD's merged RGB is matted against white when it has transparency.
                255 - ((u16::from(255 - p[c]) * u16::from(p[3]) + 127) / 255) as u8
            } else {
                p[c]
            }
        }));
        out.write_all(&plane)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_layer_records_and_pixels_from_back_to_front() {
        let layers = [
            Layer::crop("Background".into(), *b"norm", 1, 1, &[11, 22, 33, 255]).unwrap(),
            Layer::crop("Foreground".into(), *b"norm", 1, 1, &[44, 55, 66, 128]).unwrap(),
        ];
        let mut psd = Vec::new();
        write(&mut psd, 1, 1, &[28, 39, 50, 255], &layers).unwrap();

        // After the header and empty sections, read the layer count and records.
        assert_eq!(&psd[42..44], &2i16.to_be_bytes());
        let mut offset = 44;
        for name in [b"Background", b"Foreground"] {
            let extra_length =
                u32::from_be_bytes(psd[offset + 54..offset + 58].try_into().unwrap());
            let extra = offset + 58;
            assert_eq!(psd[extra + 8] as usize, name.len());
            assert_eq!(&psd[extra + 9..extra + 9 + name.len()], name);
            offset = extra + extra_length as usize;
        }
        assert_eq!(
            &psd[offset..offset + 24],
            &[
                0, 0, 11, 0, 0, 22, 0, 0, 33, 0, 0, 255, 0, 0, 44, 0, 0, 55, 0, 0, 66, 0, 0, 128
            ]
        );
    }

    #[test]
    fn empty_alpha_is_omitted_and_visible_bounds_are_tight() {
        let mut rgba = vec![255; 4 * 3 * 4];
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 0;
        }
        assert!(Layer::crop("empty".into(), *b"norm", 4, 3, &rgba).is_none());
        rgba[4 * (2 * 4 + 1) + 3] = 1;
        let layer = Layer::crop("bone".into(), *b"norm", 4, 3, &rgba).unwrap();
        assert_eq!(
            layer.bounds,
            Rect {
                x: 1,
                y: 2,
                width: 1,
                height: 1
            }
        );
        assert_eq!(layer.rgba, [255, 255, 255, 1]);
    }
}
