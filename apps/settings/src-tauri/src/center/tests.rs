use super::*;

#[test]
fn nook_is_centered_on_the_selected_monitor() {
    let m = system::Monitor {
        screen: windows::Win32::Foundation::RECT {
            left: -1600,
            top: -900,
            right: 0,
            bottom: 0,
        },
        work_left: -1600,
        work_top: -864,
        work_right: 0,
        work_bottom: -60,
        scale: 1.25,
    };
    let (x, y, w, h) = nook_bounds(&m);
    assert!((2 * x + w + 1600).abs() <= 1);
    assert!(y >= -870 && y + h <= -60);
    assert!(valid("nook"));
    assert!(valid("nook-media"));
    assert!(!valid("nook-media?file=unsafe"));
}

#[test]
fn page_requests_are_allowlisted() {
    for name in [
        "control",
        "windows",
        "notifications",
        "plugins",
        "spaces",
        "settings",
    ] {
        assert!(valid(name));
    }
    for name in ["", "file://secret", "windows?x", "../", "control\n"] {
        assert!(!valid(name));
    }
}

#[test]
fn placement_fits_small_and_negative_coordinate_displays() {
    let m = system::Monitor {
        screen: Default::default(),
        work_left: -900,
        work_top: 45,
        work_right: 0,
        work_bottom: 624,
        scale: 1.5,
    };
    let (x, y, w, h) = bounds(&m);
    assert!(x >= -900 && x + w <= 0);
    assert!(y >= 45 && y + h <= 624);
    assert_eq!(w, 630);
    assert!(h > 510);
}

#[test]
fn reject_invalid_audio_and_non_system_actions() {
    assert!(!valid_audio(Some(101), false));
    assert!(!valid_audio(Some(0), true));
    assert!(valid_audio(Some(100), false));
    assert!(valid_audio(None, true));
    assert!(action("https://example.com").is_err());
    assert!(action("ms-settings:anything").is_err());
}
