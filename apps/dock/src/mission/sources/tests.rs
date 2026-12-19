use super::*;

#[test]
fn identity_rejects_recycled_handles_and_processes() {
    let token = Owner {
        pid: 19,
        thread: 82,
        started: 100,
    };
    assert!(token.matches(Some(token)));
    assert!(!token.matches(None));
    assert!(!token.matches(Some(Owner { pid: 10, ..token })));
    assert!(!token.matches(Some(Owner {
        thread: 83,
        ..token
    })));
    assert!(!token.matches(Some(Owner {
        started: 101,
        ..token
    })));
}

#[test]
fn excluded_windows_never_supply_a_title() {
    for affinity in [1, 17, 0x40] {
        let (protected, text) = caption(Some(affinity), || panic!("read protected title"));
        assert!(protected);
        assert!(text.is_empty());
    }
}

#[test]
fn non_layered_windows_and_unicode_titles_are_supported() {
    for affinity in [Some(0), None] {
        let (protected, text) = caption(affinity, || " \u{202e}Окно\nдокумента 👩‍💻\u{2069} ".into());
        assert!(!protected);
        assert_eq!(text, "Окно документа 👩‍💻");
    }
}

#[test]
fn only_the_floating_settings_panel_is_a_helper() {
    let app = r"C:\Programs\Muelle\muelle-settings.exe";
    assert!(is_panel(app, "Muelle Ultimate"));
    assert!(is_panel(app, "DockTempo"));
    assert!(!is_panel(app, "Muelle"));
    assert!(!is_panel(r"C:\Editor.exe", "Muelle Ultimate"));
}

#[test]
fn dimensions_use_valid_screen_or_restored_bounds() {
    let valid = RECT {
        left: -1920,
        top: -30,
        right: -120,
        bottom: 1020,
    };
    assert_eq!(dimensions(valid), Some((1800, 1050)));
    assert_eq!(dimensions(RECT::default()), None);
    assert_eq!(
        dimensions(RECT {
            right: -2000,
            ..valid
        }),
        None
    );
    assert_eq!(
        dimensions(RECT {
            left: i32::MIN,
            right: 100,
            ..valid
        }),
        None
    );
}

#[test]
fn invalid_window_never_matches_an_owner() {
    assert_eq!(Owner::query(0), None);
}
