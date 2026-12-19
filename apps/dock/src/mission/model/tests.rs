use super::*;

#[test]
fn filters_titles_and_app_names_using_all_tokens() {
    assert!(matches_query("Смета в Офисе", "Editor", "сметА edi"));
    assert!(!matches_query("Смета в Офисе", "Editor", "журнал edi"));
    assert!(matches_query("", "Mail", " "));
}

#[test]
fn page_resets_and_clamps_after_close() {
    let mut p = Selection::default();
    p.jump(42, 19, 12);
    assert_eq!((p.page, p.index), (1, 6));
    p.step(-1, 19, 12);
    assert_eq!((p.page, p.index), (1, 5));
    p.jump(0, 0, 9);
    assert_eq!((p.page, p.index), (0, 0));
    p.step(-1, 4, 9);
    assert_eq!(p.index, 3);
}

#[test]
fn display_keeps_controls_clear_of_tiles() {
    for (w, h, dpi) in [
        (640, 480, 1.),
        (1366, 768, 1.25),
        (3840, 2160, 1.5),
        (1080, 1920, 1.),
    ] {
        let v = View::new(w, h, dpi, 18, 14);
        assert!(v.desks.iter().any(|(i, _)| *i == 14));
        assert!(
            v.desks
                .iter()
                .all(|(_, r)| r.y + r.h < v.area.y && r.x + r.w < v.add.x)
        );
        assert!(v.area.y + v.area.h <= v.footer.y);
        assert!((4..=24).contains(&v.capacity));
        assert!(v.add.x + v.add.w <= w);
    }
}
