//! Pure helpers for refresh-rate lists.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub w: u32,
    pub h: u32,
    pub bpp: u32,
    pub hz: u32,
}

/// Unique ascending refresh rates available at the given resolution and color depth.
/// Rates 0 and 1 mean "hardware default" in Win32 and are excluded. Width/height may be swapped
/// (rotated / portrait displays).
pub fn rates_for(modes: &[Mode], w: u32, h: u32, bpp: u32) -> Vec<u32> {
    let mut v: Vec<u32> = modes
        .iter()
        .filter(|m| ((m.w == w && m.h == h) || (m.w == h && m.h == w)) && m.bpp == bpp && m.hz > 1)
        .map(|m| m.hz)
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Rates from `available` that are exact multiples of `fps` (they pace `fps` evenly).
pub fn multiple_hint(fps: u32, available: &[u32]) -> Vec<u32> {
    if fps == 0 {
        return Vec::new();
    }
    available.iter().copied().filter(|hz| hz % fps == 0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(w: u32, h: u32, bpp: u32, hz: u32) -> Mode {
        Mode { w, h, bpp, hz }
    }

    #[test]
    fn filters_to_current_resolution() {
        let modes = [m(1920, 1080, 32, 60), m(1280, 720, 32, 100), m(1920, 1080, 16, 75), m(1920, 1080, 32, 144)];
        assert_eq!(rates_for(&modes, 1920, 1080, 32), vec![60, 144]);
    }

    #[test]
    fn dedups_and_sorts() {
        let modes = [m(1, 1, 32, 144), m(1, 1, 32, 60), m(1, 1, 32, 144), m(1, 1, 32, 120)];
        assert_eq!(rates_for(&modes, 1, 1, 32), vec![60, 120, 144]);
    }

    #[test]
    fn drops_0_and_1() {
        let modes = [m(1, 1, 32, 0), m(1, 1, 32, 1), m(1, 1, 32, 60)];
        assert_eq!(rates_for(&modes, 1, 1, 32), vec![60]);
    }

    #[test]
    fn rotated_display_matches_swapped_resolution() {
        // A portrait monitor reports its current mode as 1080x1920, while some drivers list
        // modes in landscape (1920x1080).
        let modes = [m(1920, 1080, 32, 60), m(1920, 1080, 32, 144)];
        assert_eq!(rates_for(&modes, 1080, 1920, 32), vec![60, 144]);
    }

    #[test]
    fn multiple_hint_60() {
        assert_eq!(multiple_hint(60, &[60, 75, 120, 144]), vec![60, 120]);
        assert_eq!(multiple_hint(0, &[60]), Vec::<u32>::new());
    }
}
