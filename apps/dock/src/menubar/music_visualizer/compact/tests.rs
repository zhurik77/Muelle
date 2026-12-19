use super::*;

#[test]
fn adjacent_bins_share_a_column_and_no_signal_stays_flat() {
    let silence = [0; 24];
    assert_eq!(columns(silence, true), [0; 12]);
    assert_eq!(columns([255; 24], false), [0; 12]);
    for band in 0..24 {
        let mut frame = silence;
        frame[band] = 255;
        let result = columns(frame, true);
        assert_eq!(result[band / 2], 255);
        assert_eq!(result.iter().filter(|&&v| v > 0).count(), 1);
    }
}

#[test]
fn compact_visualizer_reserves_the_actual_rounded_pixel_width() {
    for scale in [1., 1.25, 1.5, 1.75, 2., 2.5] {
        for spectrum in [false, true] {
            let layout = Layout::new(scale, spectrum);
            assert_eq!(layout.count, if spectrum { 12 } else { 4 });
            let mut end = 0.;
            for i in 0..layout.count {
                let x = layout.x(i);
                assert!(x >= end);
                end = x + layout.bar_width;
            }
            assert_eq!(layout.width(), end);
            assert!(layout.room() >= end + 4.);
            assert!(layout.room() <= 46. * scale);
        }
    }
    assert_eq!(Layout::new(1., false).room(), 22.);
}

#[test]
fn muted_paused_or_hidden_output_never_requests_capture() {
    assert!(active(true, true, true, true));
    for i in 0..4 {
        assert!(!active(i != 0, i != 1, i != 2, i != 3));
    }
}
