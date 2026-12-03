use agent_desktop_core::{AdapterError, Deadline, DeliverySemantics, ErrorCode};

use crate::system::capture::png_codec::decode_png_to_bgra;

const MAX_TEMPLATE_PIXELS: usize = 200_000;
const MIN_TEXT_PIXELS: usize = 12;
const MAX_TEXT_PERCENT: usize = 40;
const TEXT_CONTRAST: i16 = 42;

pub(super) struct TextMask {
    bits: Vec<bool>,
    pub(super) width: u32,
    pub(super) height: u32,
    dark_on_light: bool,
}

impl TextMask {
    pub(super) fn decode(png: &[u8], deadline: Deadline) -> Result<Self, AdapterError> {
        validate_png_dimensions(png)?;
        let (pixels, width, height) = decode_png_to_bgra(png, deadline)?;
        let count = usize::try_from(u64::from(width) * u64::from(height))
            .map_err(|_| invalid("The menu template dimensions overflow"))?;
        if width < 8 || height < 8 || count > MAX_TEMPLATE_PIXELS {
            return Err(invalid("The menu template must be a small, nonempty image"));
        }
        let gray = grayscale(&pixels);
        let background = border_median(&gray, width as usize, height as usize);
        let dark_on_light = background >= 128;
        let bits = mask(&gray, background, dark_on_light);
        validate_nonempty(&bits)?;
        Ok(Self {
            bits,
            width,
            height,
            dark_on_light,
        })
    }

    pub(super) fn iou(&self, pixels: &[u8]) -> Result<f64, AdapterError> {
        if pixels.len() != (self.width as usize) * (self.height as usize) * 4 {
            return Err(AdapterError::new(
                ErrorCode::ActionFailed,
                "The captured menu patch has an unexpected size",
            ));
        }
        let gray = grayscale(pixels);
        let background = border_median(&gray, self.width as usize, self.height as usize);
        let live = mask(&gray, background, self.dark_on_light);
        let mut intersection = 0usize;
        let mut union = 0usize;
        for (expected, observed) in self.bits.iter().zip(live) {
            intersection += usize::from(*expected && observed);
            union += usize::from(*expected || observed);
        }
        if union == 0 {
            return Ok(0.0);
        }
        Ok(intersection as f64 / union as f64)
    }
}

fn validate_png_dimensions(png: &[u8]) -> Result<(), AdapterError> {
    if png.len() < 24 || &png[..8] != b"\x89PNG\r\n\x1a\n" || &png[12..16] != b"IHDR" {
        return Err(invalid(
            "The menu template is not a PNG with an IHDR header",
        ));
    }
    let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    if width < 8 || height < 8 || u64::from(width) * u64::from(height) > MAX_TEMPLATE_PIXELS as u64
    {
        return Err(invalid(
            "The menu template dimensions exceed the small patch budget",
        ));
    }
    Ok(())
}

fn grayscale(bgra: &[u8]) -> Vec<u8> {
    bgra.chunks_exact(4)
        .map(|pixel| {
            let b = u32::from(pixel[0]);
            let g = u32::from(pixel[1]);
            let r = u32::from(pixel[2]);
            ((r * 299 + g * 587 + b * 114 + 500) / 1000) as u8
        })
        .collect()
}

fn border_median(gray: &[u8], width: usize, height: usize) -> u8 {
    let mut border = Vec::with_capacity((width + height) * 2);
    for x in 0..width {
        border.push(gray[x]);
        border.push(gray[(height - 1) * width + x]);
    }
    for y in 1..height - 1 {
        border.push(gray[y * width]);
        border.push(gray[y * width + width - 1]);
    }
    border.sort_unstable();
    border[border.len() / 2]
}

fn mask(gray: &[u8], background: u8, dark_on_light: bool) -> Vec<bool> {
    let background = i16::from(background);
    gray.iter()
        .map(|value| {
            let value = i16::from(*value);
            if dark_on_light {
                background - value >= TEXT_CONTRAST
            } else {
                value - background >= TEXT_CONTRAST
            }
        })
        .collect()
}

fn validate_nonempty(bits: &[bool]) -> Result<(), AdapterError> {
    let count = bits.iter().filter(|bit| **bit).count();
    if count < MIN_TEXT_PIXELS || count * 100 > bits.len() * MAX_TEXT_PERCENT {
        return Err(invalid(
            "The menu template has no sparse, distinguishable text mask",
        ));
    }
    Ok(())
}

fn invalid(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::InvalidArgs, message)
        .with_disposition(DeliverySemantics::not_delivered())
}

#[cfg(test)]
#[path = "mouse_op_match_tests.rs"]
mod tests;
