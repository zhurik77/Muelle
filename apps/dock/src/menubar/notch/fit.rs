//! Widths in physical pixels. Preserve whole pairs when the notch contracts.

pub const SYSTEM: f32 = 144.;
pub const NETWORK: f32 = 160.;
pub const METER: f32 = 116.;
pub const PAD: f32 = 13.;

#[derive(Clone, Copy, Default)]
pub struct Fit {
    pub width: f32,
    pub count: usize,
    pub codex: bool,
}

pub fn fit(room: f32, player: f32, max_count: usize, codex: bool, scale: f32) -> Fit {
    let px = |n: f32| (n * scale).round();
    let pad = px(PAD) * if player > 0. { 1. } else { 2. };
    let extra = room - player - pad;
    let show = codex && extra >= px(METER);
    let meter = if show { px(METER) } else { 0. };
    let (count, monitor) = if max_count >= 4 && extra - meter >= px(SYSTEM) + px(NETWORK) {
        (4, px(SYSTEM) + px(NETWORK))
    } else if max_count >= 2 && extra - meter >= px(SYSTEM) {
        (2, px(SYSTEM))
    } else {
        (0, 0.)
    };
    let width = if show || count > 0 {
        player + pad + meter + monitor
    } else if player > 0. {
        player
    } else {
        px(98.).min(room.max(0.))
    };
    Fit {
        width,
        count,
        codex: show,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_and_idle_share_the_same_metrics() {
        for scale in [1., 1.25, 1.5, 2.] {
            for song in [0., 148., 214.] {
                let plan = fit(800. * scale, song * scale, 4, true, scale);
                assert_eq!((plan.count, plan.codex), (4, true));
                assert!(plan.width <= 800. * scale);
                assert!(plan.width >= (song + 390.) * scale);
            }
        }
    }

    #[test]
    fn narrow_displays_keep_music_then_codex_and_whole_pairs() {
        for budget in 0..750 {
            let width = budget as f32;
            let player = width.min(180.);
            let plan = fit(width, player, 4, true, 1.);
            assert!(plan.width <= width && plan.width >= player);
            assert!([0, 2, 4].contains(&plan.count));
            if plan.count > 0 {
                assert!(plan.codex);
            }
        }
        let small = fit(320., 180., 4, true, 1.);
        assert_eq!((small.count, small.codex), (0, true));
        assert_eq!(fit(480., 180., 4, true, 1.).count, 2);
    }

    #[test]
    fn no_data_does_not_invent_readings_or_duplicate_other_usage() {
        assert_eq!(fit(700., 0., 0, false, 1.).width, 98.);
        let minimal = fit(900., 157., 0, false, 1.);
        assert_eq!(
            (minimal.count, minimal.width, minimal.codex),
            (0, 157., false)
        );
        let compact = fit(900., 157., 2, false, 1.);
        assert_eq!((compact.count, compact.codex), (2, false));
        assert_eq!(fit(64., 0., 4, true, 1.).width, 64.);
    }
}
