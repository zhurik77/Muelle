use super::*;
use std::io;

const NOW: u64 = 86_400;
const BUILD: &str = r#"{"version":1,"label":"Build","value":"OK"}"#;

#[test]
fn status_defaults_to_visible_until_expiry_and_accepts_a_utf8_bom() {
    assert_eq!(parse(BUILD, NOW).as_deref(), Some("Build OK"));
    let text = concat!(
        "\u{feff}",
        r#"{"version":1,"label":" CI ","value":" 42% ","enabled":true,"expiresAt":86401}"#
    );
    assert_eq!(parse(text, NOW).as_deref(), Some("CI 42%"));
    assert_eq!(parse(text, NOW + 1), None);
    assert_eq!(parse(text, NOW + 2), None);
}

#[test]
fn clock_rolls_over_at_midnight_in_both_directions() {
    for (offset, now, value) in [
        (-720, 0, "UTC 12:00"),
        (-1, 59, "UTC 23:59"),
        (0, 60, "UTC 00:01"),
        (330, NOW, "UTC 05:30"),
        (840, NOW - 1, "UTC 13:59"),
    ] {
        let json = format!(r#"{{"version":1,"label":"UTC","utcOffsetMinutes":{offset}}}"#);
        assert_eq!(parse(&json, now).as_deref(), Some(value));
    }
}

#[test]
fn only_the_two_v1_objects_are_accepted() {
    for text in [
        "",
        "{",
        "[]",
        r#"[1,"CI",true,"OK"]"#,
        r#"{"version":1,"label":"CI"}"#,
        r#"{"label":"CI","value":"OK"}"#,
        r#"{"version":2,"label":"CI","value":"OK"}"#,
        r#"{"version":1,"label":"CI","value":"OK","enabled":false}"#,
        r#"{"version":1,"label":"CI","value":"OK","enabled":null}"#,
        r#"{"version":1,"label":"CI","value":"OK","command":"calc"}"#,
        r#"{"version":1,"label":"CI","value":"OK","value":"NO"}"#,
        r#"{"version":1,"label":"CI","value":"OK","expiresAt":-1}"#,
        r#"{"version":1,"label":"CI","value":"OK","expiresAt":null}"#,
        r#"{"version":1,"label":"CI","value":"OK","expiresAt":"123456"}"#,
        r#"{"version":1,"label":"CI","value":"OK","utcOffsetMinutes":0}"#,
        r#"{"version":1,"label":"CI","utcOffsetMinutes":0,"expiresAt":86401}"#,
        r#"{"version":1,"label":"CI","utcOffsetMinutes":0,"value":null}"#,
        r#"{"version":1,"label":"CI","utcOffsetMinutes":-721}"#,
        r#"{"version":1,"label":"CI","utcOffsetMinutes":841}"#,
        r#"{"version":1,"label":"CI","utcOffsetMinutes":0.5}"#,
        r#"{"version":1,"label":"CI","utcOffsetMinutes":0,"enabled":false}"#,
    ] {
        assert_eq!(parse(text, NOW), None, "{text}");
    }
}

#[test]
fn text_limits_count_unicode_scalars_and_reject_control_and_direction_overrides() {
    let label = "Э".repeat(16);
    let value = "🟢".repeat(32);
    let json = |l: &str, v: &str| serde_json::json!({"version":1, "label":l,"value":v}).to_string();
    assert_eq!(
        parse(&json(&label, &value), NOW),
        Some(format!("{label} {value}"))
    );
    assert_eq!(parse(&json(&format!("{label} "), &value), NOW), None);
    assert_eq!(parse(&json(&label, &format!("{value}a")), NOW), None);
    for invalid in [
        "",
        "   ",
        "\nOK",
        "X\0",
        "X\u{85}",
        "X\u{61c}",
        "X\u{200b}",
        "X\u{200e}",
        "X\u{2028}",
        "X\u{202e}",
        "X\u{2060}",
        "X\u{2069}",
        "X\u{feff}",
    ] {
        assert_eq!(parse(&json(invalid, "ok"), NOW), None);
        assert_eq!(parse(&json("ok", invalid), NOW), None);
    }
}

#[test]
fn only_ascii_file_names_with_no_windows_devices_or_paths() {
    for good in ["0.json", "my_CI-77.json", "auxiliary.json", "COM10.json"] {
        assert!(valid_name(good));
    }
    assert!(valid_name(&format!("{}.json", "a".repeat(64))));
    assert!(!valid_name(&format!("{}.json", "a".repeat(65))));
    for bad in [
        ".json",
        "file.JSON",
        ".data.json",
        "x.js",
        "a/../x.json",
        "r:n.json",
        "_a.json",
        "ц.json",
        "con.json",
        "Aux.json",
        "COM1.json",
        "lPt9.json",
    ] {
        assert!(!valid_name(bad), "{bad}");
    }
}

/// Sole owner of an exclusively created directory under the system temp folder.
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> io::Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "muelle-plugins-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn clock_install_is_explicit_and_never_replaces_an_existing_file() -> io::Result<()> {
    let root = Scratch::new()?;
    let dir = root.0.join("plugins");
    assert!(install_clock(&dir)?);
    assert_eq!(read_from(&dir, NOW), ["UTC 00:00"]);
    fs::write(dir.join("clock.json"), BUILD)?;
    assert!(!install_clock(&dir)?);
    assert_eq!(read_from(&dir, NOW), ["Build OK"]);
    let file = root.0.join("bad");
    fs::write(&file, BUILD)?;
    assert!(install_clock(&file).is_err());
    Ok(())
}

#[test]
fn one_bad_file_never_hides_the_next_and_only_three_valid_items_fit() -> io::Result<()> {
    let root = Scratch::new()?;
    let dir = root.0.join("plugins");
    assert!(read_from(&dir, NOW).is_empty());
    assert!(!dir.exists());
    fs::create_dir(&dir)?;
    fs::create_dir(dir.join("0.json"))?;
    fs::write(dir.join("01.json"), [0xff])?;
    fs::write(dir.join("02.json"), format!("{BUILD:4097}"))?;
    fs::write(dir.join("03.json.bak"), BUILD)?;
    fs::write(dir.join("04.json"), "{")?;
    fs::write(dir.join("1.json"), format!("{BUILD:4096}"))?;
    for label in ["D", "B", "C", "A"] {
        fs::write(
            dir.join(format!("{label}.json")),
            BUILD.replace("Build", label),
        )?;
    }
    assert_eq!(read_from(&dir, NOW), ["Build OK", "A OK", "B OK"]);
    fs::remove_file(dir.join("1.json"))?;
    assert_eq!(read_from(&dir, NOW), ["A OK", "B OK", "C OK"]);
    Ok(())
}

#[cfg(any(windows, unix))]
#[test]
fn rejects_linked_files_and_directories() -> io::Result<()> {
    #[cfg(unix)]
    use std::os::unix::fs::{symlink as symlink_dir, symlink as symlink_file};
    #[cfg(windows)]
    use std::os::windows::fs::{symlink_dir, symlink_file};

    let root = Scratch::new()?;
    let dir = root.0.join("plugins");
    let outside = root.0.join("outside.json");
    fs::create_dir(&dir)?;
    fs::write(&outside, BUILD)?;
    if let Err(error) = symlink_file(&outside, dir.join("link.json")) {
        // Developer Mode or the create-symbolic-link privilege is needed on Windows.
        if cfg!(windows) && error.raw_os_error() == Some(1314) {
            return Ok(());
        }
        return Err(error);
    }
    assert!(read_from(&dir, NOW).is_empty());
    fs::write(dir.join("a.json"), BUILD)?;
    let redirect = root.0.join("redirect");
    symlink_dir(&dir, &redirect)?;
    assert!(read_from(&redirect, NOW).is_empty());
    Ok(())
}
