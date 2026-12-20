const GRID: usize = 32;
const MIN_CHANNEL_RANGE: u8 = 16;

pub(crate) fn frame_appears_blank(pixels: &[u8], width: u32, height: u32) -> bool {
    let (width, height) = (width as usize, height as usize);
    if width < 4
        || height < 4
        || width
            .checked_mul(height)
            .and_then(|area| area.checked_mul(4))
            != Some(pixels.len())
    {
        return false;
    }

    let x_margin = width / 32;
    let y_margin = height / 32;
    let top = (height / 10).max(32.min(height / 4));
    let right = width - x_margin - 1;
    let bottom = height - y_margin - 1;
    let mut min = [u8::MAX; 3];
    let mut max = [0_u8; 3];

    for row in 0..GRID {
        let y = top + row * (bottom - top) / (GRID - 1);
        for col in 0..GRID {
            let x = x_margin + col * (right - x_margin) / (GRID - 1);
            let offset = (y * width + x) * 4;
            for channel in 0..3 {
                let value = pixels[offset + channel];
                min[channel] = min[channel].min(value);
                max[channel] = max[channel].max(value);
                if max[channel] - min[channel] >= MIN_CHANNEL_RANGE {
                    return false;
                }
            }
        }
    }
    true
}

#[cfg(test)]
#[path = "frame_quality_tests.rs"]
mod tests;
