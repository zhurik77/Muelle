use super::*;
use std::time::{Duration, SystemTime};

const NOW: u64 = 1_800_000_000;

#[test]
fn displays_only_validated_fields() {
    let data = r#"{
        "endpoint":"https://api.example.test:8443/v1?query=hidden#fragment",
        "tokens_used":4200,"tokens_limit":9000,"sso_token_expiry_ms":1800002700000,
        "extra":{"private":"must never be rendered"}
    }"#;
    assert_eq!(
        usage(data, NOW).as_deref(),
        Ok("FastLLM api.example.test 4.2k/9k SSO 45m")
    );
    assert_eq!(
        usage(r#"{"endpoint":"http://127.0.0.1:8000/v1"}"#, NOW).as_deref(),
        Ok("FastLLM 127.0.0.1")
    );
}

#[test]
fn rejects_ambiguous_endpoints() {
    for endpoint in [
        "https://user:password@example.test",
        "file:///local",
        "foo",
        "https://exa_mple.test",
        "https://localhost:65536",
        "https://a..b",
        "https://-name.test",
        "https://name-.test",
        "https://bad\\host.test",
        "https://bad\u{202e}.test",
        "https:///",
        "http://127.0.0.999",
    ] {
        assert_eq!(host(endpoint), None);
    }
}

#[test]
fn sso_never_shows_zero_minutes_for_an_active_session() {
    for (delta, text) in [(1, "<1m"), (60, "1m"), (3660, "1h01m"), (86400, "1d")] {
        let data = format!(r#"{{"sso_token_expiry_ms":{}}}"#, (NOW + delta) * 1000);
        assert_eq!(usage(&data, NOW), Ok(format!("FastLLM SSO {text}")));
    }
    assert_eq!(
        usage(r#"{"sso_token_expiry_ms":1800000000000}"#, NOW),
        Err("expired")
    );
    assert_eq!(
        usage(r#"{"sso_token_expiry_ms":18446744073709551615}"#, NOW),
        Err("invalid")
    );
}

#[test]
fn rejects_invalid_counters_and_missing_data() {
    for data in [
        "{}",
        "[]",
        "broken",
        r#"{"tokens_limit":99}"#,
        r#"{"tokens_used":-1}"#,
        r#"{"tokens_used":"5"}"#,
        r#"{"tokens_used":1,"tokens_limit":0}"#,
        r#"{"tokens_used":1,"tokens_used":2}"#,
        r#"{"tokens_used":18446744073709551615}"#,
    ] {
        assert_eq!(usage(data, NOW), Err("invalid"));
    }
    assert_eq!(
        usage(r#"{"tokens_used":0}"#, NOW).as_deref(),
        Ok("FastLLM 0 tok")
    );
    assert_eq!(
        usage(r#"{"tokens_used":1550000}"#, NOW).as_deref(),
        Ok("FastLLM 1.5M tok")
    );
}

#[test]
fn total_only_source_never_displays_request_history() {
    let raw = r#"{"total_tokens":1000000000,"recent":[{"private":"never render"}]}"#;
    assert_eq!(stats(raw).as_deref(), Ok("FastLLM 1B tok"));
    assert_eq!(stats(r#"{"total_tokens":-1}"#), Err("invalid"));
    assert_eq!(stats(r#"{"tokens_used":1}"#), Err("invalid"));
}

#[test]
fn source_must_be_an_absolute_local_telemetry_file() {
    for name in [
        "usage.json",
        "../usage.json",
        "config.json",
        "/tmp/file.json",
    ] {
        assert_eq!(snapshot(Path::new(name), "usage.json", NOW), Err("invalid"));
    }
    #[cfg(windows)]
    for name in [
        r"\\server\share\usage.json",
        r"\\?\C:\temp\usage.json",
        r"C:\temp\..\usage.json",
    ] {
        assert_eq!(snapshot(Path::new(name), "usage.json", NOW), Err("invalid"));
    }
}

#[test]
fn omits_oversized_host_instead_of_truncating_the_session() {
    let data = r#"{"endpoint":"https://long-endpoint-name.example.test","tokens_used":2000,"sso_token_expiry_ms":1800002700000}"#;
    assert_eq!(usage(data, NOW).as_deref(), Ok("FastLLM 2k tok SSO 45m"));
}

fn temporary_directory() -> std::io::Result<PathBuf> {
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("muelle-fastllm-{}-{id}", std::process::id()));
    fs::create_dir(&root)?;
    Ok(root)
}

#[test]
fn private_location_accepts_a_single_stats_path_only() -> std::io::Result<()> {
    let root = temporary_directory()?;
    let catalog = root.join(".catalog");
    let location = catalog.join("fastllm-stats-path.txt");
    let path = root.join("stats.json");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    fs::create_dir(&catalog)?;
    fs::write(&path, r#"{"total_tokens":7150}"#)?;
    assert_eq!(private_stats(&root, now), Err("missing"));
    fs::write(
        &location,
        root.join("config.json").to_string_lossy().as_bytes(),
    )?;
    assert_eq!(private_stats(&root, now), Err("invalid"));
    fs::write(&location, format!("{}\n{}", path.display(), path.display()))?;
    assert_eq!(private_stats(&root, now), Err("invalid"));
    fs::write(&location, format!("\u{feff}{}\r\n", path.display()))?;
    assert_eq!(private_stats(&root, now).as_deref(), Ok("FastLLM 7.1k tok"));
    fs::remove_file(location)?;
    fs::remove_dir(catalog)?;
    fs::remove_file(path)?;
    fs::remove_dir(root)
}

#[test]
fn isolated_snapshots_expire_and_do_not_mask_an_invalid_primary() -> std::io::Result<()> {
    let root = temporary_directory()?;
    let primary = root.join("usage.json");
    let fallback = root.join("stats.json");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    assert_eq!(sources(&primary, None, now), Err("missing"));
    fs::write(&fallback, r#"{"total_tokens":543}"#)?;
    assert_eq!(
        sources(&primary, Some(&fallback), now).as_deref(),
        Ok("FastLLM 543 tok")
    );
    fs::write(&primary, "\u{feff}{\"tokens_used\":10}")?;
    assert_eq!(
        sources(&primary, Some(&fallback), now).as_deref(),
        Ok("FastLLM 10 tok")
    );
    let file = fs::File::options().write(true).open(&primary)?;
    file.set_modified(UNIX_EPOCH + Duration::from_secs(now - MAX_AGE - 1))?;
    assert_eq!(sources(&primary, Some(&fallback), now), Err("stale"));
    file.set_modified(UNIX_EPOCH + Duration::from_secs(now + 600))?;
    assert_eq!(sources(&primary, None, now), Err("invalid"));
    drop(file);
    fs::write(&primary, vec![b' '; (MAX_SIZE + 1) as usize])?;
    assert_eq!(sources(&primary, None, now), Err("invalid"));
    fs::remove_file(primary)?;
    fs::remove_file(fallback)?;
    fs::remove_dir(root)
}
