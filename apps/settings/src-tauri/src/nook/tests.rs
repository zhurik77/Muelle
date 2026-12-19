use super::*;

#[test]
fn only_center_owns_the_nook_commands() {
    assert!(check_label("center").is_ok());
    for label in ["", "main", "center-extra", "Center"] {
        assert!(check_label(label).is_err());
    }
}

#[test]
fn accepts_only_named_media_actions() {
    assert_eq!(Action::parse("read"), Ok(Action::Read));
    assert_eq!(Action::parse("play-pause"), Ok(Action::PlayPause));
    assert_eq!(Action::parse("next"), Ok(Action::Next));
    assert_eq!(Action::parse("previous"), Ok(Action::Previous));
    for bad in ["open", "READ", "next\n", "next;cmd", "", "play"] {
        assert!(Action::parse(bad).is_err());
    }
}

#[test]
fn art_and_media_labels_are_bounded_and_plain() {
    assert!(valid_size(1));
    assert!(valid_size(512 * 1024));
    assert!(!valid_size(0));
    assert!(!valid_size(512 * 1024 + 1));
    assert!(!valid_size(u64::MAX));
    assert_eq!(text(" \u{202e}Новая\nпесня 🎧\u{2069} "), "Новая песня 🎧");
    assert_eq!(text(&"ы".repeat(900)).chars().count(), 256);
}

#[test]
fn reject_non_local_and_ambiguous_names_before_any_file_io() {
    for path in [
        "",
        "file.txt",
        "https://example.org",
        "file:///C:/test",
        r"C:relative",
        r"C:\",
        r"\name",
        r"\\host\share\file",
        r"\\?\C:\file.txt",
        r"\\.\pipe\name",
        r"C:\X\..\test",
        r"C:\X\.\test",
        r"C:\X\a.txt:stream",
        r"C:\X\..\a.txt",
        r"C:\X\\file.txt",
        r"C:\X\file.",
        r"C:\X\file ",
        r"C:\NUL.TXT",
        r"C:\dir\PRN",
        r"C:\com1.ini",
        r"C:\LPT².xyz",
        r"C:\folder\AUX .txt",
        r"C:\CONOUT$",
        r"C:\a?b",
        "C:\\a\0b",
    ] {
        assert!(!path_shape(path), "{path:?}");
    }
    assert!(!path_shape(&format!(r"C:\{}", "a".repeat(32_768))));
    for path in [r"C:\File.txt", r"z:\Работа\счёт №1.xlsx", r"C:\COM10.txt"] {
        assert!(path_shape(path));
    }
    for kind in [0, 1, 4, 7] {
        assert!(!local_drive(kind));
    }
    for kind in [2, 3, 5, 6] {
        assert!(local_drive(kind));
    }
}

#[test]
fn guards_require_an_existing_regular_file() -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let valid = exe.to_str().ok_or("exe")?;
    assert!(guard_file(valid).is_ok());
    assert!(guard_file(exe.parent().and_then(Path::to_str).ok_or("parent")?).is_err());
    assert!(guard_file(&format!("{valid}.missing")).is_err());
    Ok(())
}

#[test]
fn hdrop_bytes_encode_one_utf16_path_without_touching_the_clipboard() {
    let path = r"C:\Перенос\файл 🎧.txt";
    let packet = drop_bytes(path);
    assert_eq!(&packet[..4], &20u32.to_le_bytes());
    assert_eq!(&packet[4..16], &[0; 12]);
    assert_eq!(&packet[16..20], &1u32.to_le_bytes());
    let expected: Vec<_> = path.encode_utf16().chain([0, 0]).collect();
    assert_eq!(packet[20..].len(), expected.len() * 2);
    let encoded = packet[20..]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    assert_eq!(encoded, expected);
}

#[test]
fn mixed_batches_keep_local_files_and_reject_all_invalid_selections()
-> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let valid = exe.to_str().ok_or("exe")?.to_owned();
    let dir = exe
        .parent()
        .and_then(Path::to_str)
        .ok_or("parent")?
        .to_owned();
    let remote = r"\\remote\share\file".to_owned();
    let missing = format!("{valid}.missing");
    let mixed = vec![dir.clone(), valid.clone(), remote.clone(), missing.clone()];
    assert_eq!(validate_selection(mixed), Ok(vec![valid]));
    assert!(validate_selection(vec![remote, dir, missing]).is_err());
    Ok(())
}

#[test]
fn picker_cancellation_and_batch_limits_are_explicit() {
    assert!(validate_selection(vec![]).is_ok_and(|files| files.is_empty()));
    assert!(validate_selection(vec![String::new(); 33]).is_err());
    assert!(validate_selection(vec![r"\\remote\file".into()]).is_err());
}
