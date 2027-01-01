// Copyright 2006 The Android Open Source Project.
// Ported from SkColorPriv.h, see upstream/SKIA-LICENSE.

// SkPMSrcOver for premultiplied 8-bit RGBA. The +1 in SkAlpha255To256
// ensures that an opaque background remains opaque at every source alpha.
#[inline]
pub fn src_over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    let scale = 256 - u16::from(src[3]);
    std::array::from_fn(|i| {
        let back = (u16::from(dst[i]) * scale) >> 8;
        src[i].saturating_add(back as u8)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn white_canvas_stays_opaque() {
        for a in 0..=255 {
            assert_eq!(
                src_over([a, 0, 0, a], [255; 4]),
                [255, 255 - a, 255 - a, 255]
            );
        }
        assert_eq!(src_over([0; 4], [6, 7, 9, 10]), [6, 7, 9, 10]);
        assert_eq!(
            src_over([200, 120, 40, 128], [150, 90, 128, 192]),
            [255, 165, 104, 224]
        );
    }
}
