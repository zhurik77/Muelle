use super::*;

const SCREEN: Rect = Rect {
    x: 64,
    y: 180,
    w: 1792,
    h: 820,
};
const WIDE: (i32, i32) = (1600, 900);

fn within(outer: Rect, inner: Rect) -> bool {
    inner.w > 0
        && inner.h > 0
        && inner.x >= outer.x
        && inner.x + inner.w <= outer.x + outer.w
        && inner.y >= outer.y
        && inner.y + inner.h <= outer.y + outer.h
}

fn verify(area: Rect, sizes: &[(i32, i32)], scale: f32) {
    let tiles = arrange(area, sizes, scale);
    assert_eq!(tiles.len(), sizes.len());
    for (i, tile) in tiles.iter().enumerate() {
        let Tile { image, caption } = *tile;
        let (w, h) = sizes[i];
        assert!(within(area, image) && within(area, caption));
        assert_eq!(image.y + image.h, caption.y);
        assert!(caption.w >= image.w);
        assert!((image.x * 2 + image.w - caption.x * 2 - caption.w).abs() <= 1);
        assert!(caption.h as f32 >= scale * 24.);
        // At most a pixel of error when keeping the source aspect ratio.
        let error = (image.w as i64 * h as i64 - image.h as i64 * w as i64).abs();
        assert!(error <= i64::from(w.max(h)), "{image:?} vs {w}x{h}");
        for other in &tiles[i + 1..] {
            let b = other.caption;
            assert!(
                caption.x + caption.w < b.x
                    || b.x + b.w < caption.x
                    || caption.y + caption.h < other.image.y
                    || b.y + b.h < image.y,
                "Overlapping tiles {tile:?} and {other:?}"
            );
        }
    }
}

#[test]
fn negative_origins_and_half_open_boundaries() {
    let area = Rect {
        x: -10,
        y: -20,
        w: 8,
        h: 12,
    };
    assert!(area.contains(-10, -20));
    assert!(area.contains(-3, -9));
    assert!(!area.contains(-2, -9));
    assert!(!area.contains(-3, -8));
    assert!(!area.contains(-11, -9));
}

#[test]
fn one_window_is_framed_and_centered_even_on_ultrawide_monitors() {
    for size in [WIDE, (1080, 1920), (4000, 800)] {
        let Tile { image, caption } = arrange(SCREEN, &[size], 1.)[0];
        assert!(image.w < SCREEN.w * 3 / 4);
        assert!(image.h + caption.h < SCREEN.h * 3 / 4);
        assert!((image.x * 2 + image.w - SCREEN.x * 2 - SCREEN.w).abs() <= 1);
        assert!((image.y * 2 + image.h + caption.h - SCREEN.y * 2 - SCREEN.h).abs() <= 1);
        assert!(image.w > 250);
    }
}

#[test]
fn regular_shapes_fill_the_screen_without_distorting_previews() {
    for (n, rows) in [(2, 1), (4, 2), (6, 2), (9, 3), (12, 3), (24, 4)] {
        let sizes = vec![WIDE; n];
        verify(SCREEN, &sizes, 1.);
        let tiles = arrange(SCREEN, &sizes, 1.);
        let first = tiles[0];
        let last = tiles[n - 1];
        assert_eq!(
            tiles.iter().filter(|t| t.image.y == first.image.y).count(),
            n / rows
        );
        assert!(
            (first.image.y + last.caption.y + last.caption.h - SCREEN.y * 2 - SCREEN.h).abs() <= 2
        );
        let covered: i32 = tiles.iter().map(|t| t.image.w * t.image.h).sum();
        assert!(
            covered > SCREEN.w * SCREEN.h * 42 / 100,
            "underfilled {n} windows"
        );
    }
}

#[test]
fn mixed_aspect_ratios_stay_distinct_across_counts_and_dpi() {
    let sizes = [
        WIDE,
        (1080, 1920),
        (4000, 1200),
        (780, 792),
        (1600, 1200),
        (1440, 900),
        (1, 500),
        (8100, 1),
    ];
    for scale in [1., 1.25, 1.5, 2.] {
        for (w, h) in [(1480, 750), (760, 1100), (3300, 1430)] {
            let area = Rect {
                x: -w,
                y: -100,
                w,
                h,
            };
            for n in 1..=24 {
                let windows: Vec<_> = sizes.iter().copied().cycle().take(n).collect();
                verify(area, &windows, scale);
            }
        }
    }
}

#[test]
fn malformed_sources_and_empty_views_are_safe() {
    assert!(arrange(SCREEN, &[], 1.).is_empty());
    assert!(arrange(Rect { h: 0, ..SCREEN }, &[WIDE], 1.).is_empty());
    assert!(arrange(Rect { w: -1, ..SCREEN }, &[WIDE], 1.).is_empty());
    let windows = [(0, 700), (-1, 500), (1920, 0)];
    let fallback = arrange(SCREEN, &[WIDE; 3], 1.);
    for scale in [f32::NAN, 0., -1., f32::INFINITY] {
        assert_eq!(arrange(SCREEN, &windows, scale), fallback);
    }
}

#[test]
fn arrows_follow_rows_instead_of_skipping_to_a_distant_aligned_window() {
    let rows = arrange(SCREEN, &[WIDE; 9], 1.);
    assert_eq!(neighbor(&rows, 4, -1, 0), 3);
    assert_eq!(neighbor(&rows, 4, 1, 0), 5);
    assert_eq!(neighbor(&rows, 4, 0, -1), 1);
    assert_eq!(neighbor(&rows, 4, 0, 1), 7);
    assert_eq!(neighbor(&rows, 3, -1, 0), 3);
    assert_eq!(neighbor(&rows, 8, 1, 0), 8);
    assert_eq!(neighbor(&rows, 5, 0, 0), 5);
    assert_eq!(neighbor(&rows, 99, 1, 0), 8);
    assert_eq!(neighbor(&[], 0, 1, 0), 0);
    let staggered = arrange(SCREEN, &[WIDE; 5], 1.);
    assert_eq!(neighbor(&staggered, 0, 0, 1), 3);
    assert_eq!(neighbor(&staggered, 2, 0, 1), 4);
}
