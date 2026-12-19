use super::*;

fn raw(ids: &[u8]) -> Vec<u8> {
    ids.iter().flat_map(|&id| [id; 16]).collect()
}

fn state(ids: &[u8], current: u8) -> State {
    State::parse(&raw(ids), Some(&[current; 16])).unwrap_or_else(|| panic!("fixture"))
}

#[test]
fn shell_guid_field_order_matches_com_and_desktop_name_keys() {
    let registry = [
        0x33, 0x22, 0x11, 0, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
    ];
    let id = GUID::from_u128(0x00112233_4455_6677_8899_aabbccddeeff);
    assert_eq!(guid(&registry), Some(id));
    assert_eq!(
        format!("{{{id:?}}}"),
        "{00112233-4455-6677-8899-AABBCCDDEEFF}"
    );
    assert_eq!(guid(&registry[1..]), None);
}

#[test]
fn a_single_desktop_can_precede_the_current_value_but_never_guess_with_two() {
    assert_eq!(State::parse(&raw(&[2]), None), Some(state(&[2], 2)));
    assert_eq!(State::parse(&raw(&[2, 5]), None), None);
    assert_eq!(state(&[2, 5, 3], 5).current, 1);
}

#[test]
fn reject_torn_unknown_duplicate_or_excessive_registry_values() {
    for ids in [
        vec![],
        vec![1, 1],
        vec![1, 0],
        vec![1; MAX_DESKTOPS + 1],
        vec![2, 3],
    ] {
        assert!(State::parse(&raw(&ids), Some(&[1; 16])).is_none());
    }
    assert!(State::parse(&[1; 17], Some(&[1; 16])).is_none());
    assert!(State::parse(&[1; 16], Some(&[1; 17])).is_none());
    assert!(State::parse(&[1; 16], Some(&[2; 16])).is_none());
}

#[test]
fn switching_steps_use_the_original_order_and_never_wrap() {
    let original = state(&[9, 7, 8], 7);
    assert_eq!(original.step(1, 0), Some((VK_LEFT, 0)));
    assert_eq!(original.step(1, 2), Some((VK_RIGHT, 2)));
    assert_eq!(original.step(0, 2), Some((VK_RIGHT, 1)));
    assert_eq!(original.step(2, 0), Some((VK_LEFT, 1)));
    assert_eq!(original.step(1, 1), None);
    assert_eq!(original.step(3, 0), None);
    assert_eq!(original.step(1, 3), None);
    assert_eq!(original.position(&state(&[9, 7, 8], 8)), Some(2));
    assert_eq!(original.position(&state(&[7, 9, 8], 8)), None);
    assert_eq!(original.position(&state(&[9, 7], 9)), None);
}

#[test]
fn create_requires_a_new_current_guid_and_the_existing_desktops() {
    let old = state(&[2, 3], 3);
    assert!(old.created(&state(&[2, 3, 4], 4)));
    assert!(old.created(&state(&[2, 4, 3], 4)));
    assert!(!old.created(&state(&[2, 3, 4], 2)));
    assert!(!old.created(&state(&[2, 4], 4)));
    assert!(!old.created(&state(&[2, 4, 5], 4)));
}

#[test]
fn desktop_names_are_bounded_plain_text() {
    assert_eq!(name_text(&[65, 10, 66, 0, 67]), "AB");
    assert_eq!(name_text(&[0x202e, 0x0414, 0x043e, 0x043c, 0]), "Дом");
    assert_eq!(name_text(&[0xd800, 0]), "");
    assert_eq!(name_text(&[65; 200]).chars().count(), 80);
}

#[test]
fn key_sequence_never_leaves_a_modifier_down() {
    for key in [VK_LEFT, VK_RIGHT, VK_D] {
        let inputs = chord(key);
        for i in 0..3 {
            // SAFETY: chord only produces keyboard INPUTs.
            let (down, up) = unsafe { (inputs[i].Anonymous.ki, inputs[5 - i].Anonymous.ki) };
            assert_eq!(down.wVk, up.wVk);
            assert!(!down.dwFlags.contains(KEYEVENTF_KEYUP));
            assert!(up.dwFlags.contains(KEYEVENTF_KEYUP));
            assert_eq!(
                down.dwFlags.contains(KEYEVENTF_EXTENDEDKEY),
                down.wVk != VK_LCONTROL && down.wVk != VK_D
            );
        }
    }
}
