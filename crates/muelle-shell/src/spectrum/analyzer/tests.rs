use super::Analyzer;
use std::f32::consts::TAU;

fn tone(rate: u32, hz: f32, volume: f32) -> [u8; 24] {
    let mut analyzer = Analyzer::new(rate);
    for i in 0..rate / 4 {
        analyzer.push(volume * (TAU * hz * (i as f32 / rate as f32)).sin());
    }
    analyzer.bands()
}

fn peak(bands: [u8; 24]) -> (usize, u8) {
    bands
        .into_iter()
        .enumerate()
        .max_by_key(|&(_, v)| v)
        .unwrap_or_default()
}

#[test]
fn logarithmic_frequency_order_matches_the_source_rate() {
    // At 40 Hz..16 kHz, the octave from 1 kHz to 2 kHz crosses about three bars.
    for rate in [44_100, 48_000, 96_000, 192_000] {
        for (hz, expected) in [(63., 1), (440., 9), (1000., 12), (2000., 15), (8000., 21)] {
            let (index, level) = peak(tone(rate, hz, 0.5));
            assert!(
                index.abs_diff(expected) <= 1,
                "{hz} Hz @ {rate}: bar {index}"
            );
            assert!(level > 125, "{hz} Hz @ {rate}: level {level}");
        }
    }
}

#[test]
fn separates_simultaneous_tones_across_overlapping_frames() {
    let mut analyzer = Analyzer::new(48_000);
    for frame in 0..8 {
        for i in frame * 1600..(frame + 1) * 1600 {
            let phase = TAU * i as f32 / 48_000.;
            analyzer.push(0.35 * (220. * phase).sin() + 0.2 * (4000. * phase).sin());
        }
        let bands = analyzer.bands();
        if frame >= 2 {
            assert!(bands[6] > 140 && bands[18] > 140, "{bands:?}");
            assert!(bands[10..16].iter().all(|&b| b < 20), "{bands:?}");
        }
    }
}

#[test]
fn preserves_relative_loudness_and_ignores_noise_floor() {
    let levels =
        [0.00001, 0.001, 0.05, 0.95].map(|amplitude| peak(tone(48_000, 925., amplitude)).1);
    assert_eq!(levels[0], 0);
    assert!(
        levels.windows(2).all(|pair| pair[0] < pair[1]),
        "{levels:?}"
    );
}

#[test]
fn silence_dc_and_invalid_samples_cannot_light_up_bars() {
    for rate in [0, 8000, 48_000, u32::MAX] {
        let mut analyzer = Analyzer::new(rate);
        assert_eq!(analyzer.bands(), [0; 24]);
        for sample in [
            0.25,
            f32::NAN,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::MAX,
            0.,
        ] {
            for _ in 0..32_768 {
                analyzer.push(sample);
            }
            assert_eq!(analyzer.bands(), [0; 24], "sample {sample} @ {rate}");
        }
    }
}

#[test]
fn silent_packets_flush_the_previous_audio() {
    let mut analyzer = Analyzer::new(48_000);
    for i in 0..6000 {
        analyzer.push((TAU * i as f32 / 48.).sin());
    }
    assert!(peak(analyzer.bands()).1 > 0);
    for _ in 0..6000 {
        analyzer.push(0.);
    }
    assert_eq!(analyzer.bands(), [0; 24]);
}

#[test]
fn low_sample_rate_uses_the_available_bandwidth() {
    let (index, level) = peak(tone(8000, 3600., 0.2));
    assert_eq!(index, 23);
    assert!(level > 100);
}

#[test]
fn rounding_at_unusual_sample_rates_cannot_leave_empty_bass_bands() {
    for rate in [9100, 11_700, 374_488] {
        let analyzer = Analyzer::new(rate);
        assert!(
            analyzer.edges.windows(2).all(|pair| pair[0] < pair[1]),
            "{rate}"
        );
    }
}
