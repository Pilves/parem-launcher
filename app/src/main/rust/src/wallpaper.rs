//! Choose Android's power-of-two decode sample before allocating any pixels.
//! Zero budget means only the centre-crop constraint applies.
pub(crate) fn sample(src_w: i32, src_h: i32, width: i32, height: i32, budget: i64) -> i32 {
    if src_w <= 0 || src_h <= 0 {
        return 1;
    }
    // Even four screens at i32::MAX on both axes fit in u64.
    let (w, h) = (src_w as u64, src_h as u64);
    let (width, height) = (width.max(0) as u64, height.max(0) as u64);
    let mut sample = 1;
    if width > 0 && height > 0 {
        let scale = (w / width).min(h / height);
        while sample * 2 <= scale {
            sample *= 2;
        }
    }
    if budget > 0 {
        let limit = (budget as u64).max(4 * width * height);
        // JPEG decoders can round each sampled edge up independently.
        while w.div_ceil(sample) * h.div_ceil(sample) > limit {
            sample *= 2;
        }
    }
    sample as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAP: i64 = 4096 * 4096;

    #[test]
    fn only_a_decode_budget_can_force_an_upscaled_crop() {
        assert_eq!(sample(6400, 10240, 1600, 2560, CAP), 4);
        assert_eq!(sample(20000, 2000, 1080, 2400, 0), 1);
        assert_eq!(sample(20000, 2000, 1080, 2400, CAP), 2);
        assert_eq!(sample(2879, 6399, 1440, 3200, CAP), 1);
        assert_eq!(sample(-1, -1, 1080, 2400, CAP), 1);
    }

    #[test]
    fn image_headers_cannot_overflow_the_budget_check() {
        assert_eq!(sample(i32::MAX, i32::MAX, 1, 1, 0), 1 << 30);
        assert_eq!(sample(i32::MAX, i32::MAX, 1080, 2400, CAP), 1 << 19);
        assert_eq!(sample(i32::MAX, i32::MAX, i32::MAX, i32::MAX, CAP), 1);
        assert_eq!(sample(8193, 8191, 8193, 1, CAP), 4);
    }
}
