//! Everything a preview needs except its pixels, for frontends that compute those on
//! the GPU.

use crate::image::Image;
use crate::process::{
    PreviewSize, StretchInfo, StretchParams, bin_rows, debayer_stats, preview_size, stretch_luts,
};
use crate::stats::median_mad;

const STATS_SAMPLES_PER_CHANNEL: usize = 1_000_000;

pub struct PreviewPlan {
    pub width: usize,
    pub height: usize,
    /// Bayer images are interpolated if 1.
    pub bin: usize,
    pub luts: Vec<Vec<u8>>,
    pub stretch: StretchInfo,
}

impl PreviewPlan {
    pub fn new(img: &Image, side: Option<usize>, params: StretchParams) -> Self {
        let size = preview_size(img, side);
        let (luts, stretch) = stretch_luts(&stats(img, size), params);
        Self {
            width: size.width,
            height: size.height,
            bin: size.bin,
            luts,
            stretch,
        }
    }
}

fn stats(img: &Image, size: PreviewSize) -> Vec<(f64, f64)> {
    match img.bayer {
        Some(bayer) if size.bin == 1 => debayer_stats(img, bayer),
        _ => {
            let step = (size.width * size.height / STATS_SAMPLES_PER_CHANNEL).max(1);
            let planes = bin_rows(img, size, step);
            planes.iter().map(|p| median_mad(p)).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::testutil::{image, noise};
    use crate::process::{Rgba8, render_preview};
    use crate::process::{clip_stats, mtf};

    #[test]
    fn plans_match_the_rendered_preview() {
        let (w, h) = (90, 61);
        let data: Vec<u16> = (0..w * h).map(|i| (900 + noise(i, 400)) as u16).collect();
        for bayer in [None, Some("RGGB"), Some("GBRG")] {
            let img = image(w, h, bayer, &data);
            let clip = clip_stats(&img);
            for side in [None, Some(45), Some(30), Some(9), Some(1)] {
                let params = StretchParams::default();
                let plan = PreviewPlan::new(&img, side, params);
                let (r, _) = render_preview::<Rgba8>(&img, &clip, side, params);
                assert_eq!(
                    (plan.width, plan.height, plan.bin),
                    (r.width, r.height, r.bin)
                );
                assert_eq!(
                    plan.stretch.medians, r.stretch.medians,
                    "{bayer:?} {side:?}"
                );
                assert_eq!(plan.stretch.midtones, r.stretch.midtones);
            }
        }
    }

    #[test]
    fn sampled_statistics_give_nearly_the_same_stretch() {
        let (w, h) = (4000, 3000);
        let data: Vec<u16> = (0..w * h)
            .map(|i| (900 + i / w / 10 + noise(i, 400) as usize) as u16)
            .collect();
        let img = image(w, h, None, &data);
        let params = StretchParams::default();
        let plan = PreviewPlan::new(&img, Some(2000), params);
        let exact = render_preview::<Rgba8>(&img, &clip_stats(&img), Some(2000), params);
        let (a, b) = (&plan.stretch, &exact.0.stretch);
        let shown = |s: &StretchInfo| mtf(s.midtones, b.medians[0] - s.shadows) * 255.0;
        assert!((shown(a) - shown(b)).abs() < 1.0);
    }
}
