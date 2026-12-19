use super::*;

#[test]
fn mission_has_a_dedicated_non_conflicting_shortcut() {
    assert!(owns(MISSION));
    assert_ne!(WINDOWS, MISSION);
    assert_ne!(CYCLE, MISSION);
    assert!(!owns(MISSION + 1));
}

fn window(hwnd: isize, app: &str) -> TrackedWindow {
    TrackedWindow {
        hwnd,
        app_id: app.to_owned(),
        minimized: false,
    }
}

#[test]
fn cycling_keeps_the_z_order_ring_across_focus_changes() {
    let a = [
        window(4, "A"),
        window(1, "B"),
        window(2, "A"),
        window(3, "A"),
    ];
    let b = [
        window(2, "A"),
        window(4, "A"),
        window(1, "B"),
        window(3, "A"),
    ];
    let mut cycle = Cycle::default();
    assert_eq!(cycle.next(&a, 4), Some(2));
    assert_eq!(cycle.next(&b, 2), Some(3));
    assert_eq!(cycle.next(&b, 3), Some(4));
    assert_eq!(cycle.next(&b, 1), None);
    assert_eq!(cycle.next(&a, 100), None);
}

#[test]
fn never_targets_a_closed_or_reassigned_window() {
    let mut cycle = Cycle::default();
    assert_eq!(
        cycle.next(&[window(1, "A"), window(2, "A"), window(3, "A")], 1),
        Some(2)
    );
    assert_eq!(cycle.next(&[window(2, "A"), window(3, "B")], 2), None);
    assert_eq!(cycle.next(&[window(2, ""), window(4, "")], 2), None);
}
