#![allow(clippy::unwrap_used)]
use super::*;
use serde_json::{Value, json};
use std::io;

const NOW: u64 = 1_798_028_800;

fn event(at: &str, limits: Value, tokens: u64) -> String {
    json!({
        "timestamp":at,"type":"event_msg","payload":{
            "type":"token_count","rate_limits":limits,
            "info":{"total_token_usage":{"total_tokens":tokens}}
        }
    })
    .to_string()
}

fn quota(percent: f64, minutes: u64) -> Value {
    json!({"used_percent":percent,"window_minutes":minutes,"resets_at":NOW+3601})
}

fn recent(limits: Value) -> String {
    event("2026-12-23T12:26:39.123Z", limits, 121_567)
}

fn parse(line: &str) -> Option<Usage> {
    let mut latest = Latest::default();
    latest.ingest(line.as_bytes(), NOW);
    latest.usage()
}

#[test]
fn actual_weekly_primary_does_not_assume_a_five_hour_limit() {
    let line = recent(json!({"limit_id":"codex","primary":quota(91.0,10080),"secondary":null}));
    let usage = parse(&line).unwrap();
    assert_eq!(usage.compact(), "Codex 91%");
    assert_eq!(usage.percent(), Some(91));
    assert!(usage.describe(true, NOW).contains("7 д"));
    assert!(usage.describe(false, NOW).contains("7 d"));
    assert!(usage.describe(false, NOW).contains("1 h 1 min"));
}

#[test]
fn two_windows_secondary_only_and_reset() {
    let mut q = json!({"primary":quota(21.3,300),"secondary":quota(54.5,10080)});
    let usage = parse(&recent(q.clone())).unwrap();
    assert_eq!(usage.compact(), "Codex 21%");
    assert!(usage.describe(false, NOW).contains("5 h"));
    assert!(usage.describe(true, NOW).contains("55%"));
    q["primary"]["resets_at"] = json!(NOW);
    assert_eq!(parse(&recent(q)).unwrap().compact(), "Codex 55%");
}

#[test]
fn no_rate_limit_uses_explicit_session_units() {
    let usage = parse(&recent(Value::Null)).unwrap();
    assert_eq!(usage.compact(), "Codex 121k tok");
    assert_eq!(usage.percent(), None);
    assert!(usage.tooltip(true).contains("121567"));
    assert!(usage.tooltip(false).contains("session"));
    for (n, expected) in [(0, "0"), (999, "999"), (1000, "1k"), (1_234_567, "1.2M")] {
        assert_eq!(format_tokens(n), expected);
    }
}

#[test]
fn ignore_bad_data_and_unrelated_telemetry() {
    let mut raw: Value = serde_json::from_str(&recent(json!({"primary":quota(20.0,300)}))).unwrap();
    for (field, val) in [
        ("/type", json!("response_item")),
        ("/payload/type", json!("agent_message")),
        ("/timestamp", json!("2026-01-01T00:00:00Z")),
        ("/timestamp", json!("2036-01-01T00:00:00Z")),
        ("/timestamp", json!("2026-02-29T00:00:00Z")),
        ("/timestamp", json!("é👩‍🚀")),
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(field).unwrap() = val;
        assert!(parse(&bad.to_string()).is_none());
    }
    raw["payload"]["info"] = Value::Null;
    for n in [-1., 101.] {
        raw["payload"]["rate_limits"]["primary"] = quota(n, 300);
        assert!(parse(&raw.to_string()).is_none());
    }
    raw["payload"]["rate_limits"] = json!({"limit_id":"other","primary":quota(15.,300)});
    assert!(parse(&raw.to_string()).is_none());
    assert!(parse("{").is_none());
}

#[test]
fn timestamps_and_date_segments() {
    assert_eq!(timestamp_ms("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(
        timestamp_ms("2026-12-23T12:26:40.153Z"),
        Some(NOW * 1000 + 153)
    );
    assert_eq!(timestamp_ms("2024-02-29T00:00:00Z"), Some(1709164800000));
    assert_eq!(timestamp_ms("2024-02-29T01:02:60Z"), None);
    assert!(timestamp_ms("2024-02-29T01:02:03.abcZ").is_none());
}

#[test]
fn read_only_local_absolute_paths() {
    assert!(!local_home(Path::new(r"\\server\share\sessions")));
    assert!(!local_home(Path::new(r"\\?\UNC\server\share\sessions")));
    assert!(!local_home(&std::env::temp_dir().join("../outside")));
    assert!(local_home(&std::env::temp_dir()));
}

#[test]
fn newer_quota_wins_inside_the_same_second() {
    let older = recent(json!({"primary":quota(10.,300)}));
    let newer = recent(json!({"primary":quota(50.,300)})).replace(".123Z", ".777Z");
    let mut latest = Latest::default();
    latest.ingest(older.as_bytes(), NOW);
    latest.ingest(newer.as_bytes(), NOW);
    assert_eq!(latest.usage().unwrap().percent(), Some(50));
}

#[test]
fn bounded_tails_use_the_latest_event_across_sessions() -> io::Result<()> {
    let dir = std::env::temp_dir().join(format!("muelle-codex-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let day = dir.join("sessions/2026/12/23");
    fs::create_dir_all(&day)?;
    let old = event("2026-12-23T12:26:37Z", json!({"primary":quota(35.,300)}), 0);
    let new = recent(json!({"primary":quota(89.,300)}));
    let padding = "x".repeat(TAIL_BYTES * 2);
    fs::write(day.join("rollout-1.jsonl"), format!("{padding}\n{new}\n{{"))?;
    fs::write(day.join("rollout-2.jsonl"), format!("{old}\n"))?;
    fs::write(
        day.join("other.jsonl"),
        recent(json!({"primary":quota(1.,300)})),
    )?;
    fs::write(day.join("rollout-3.jsonl"), recent(Value::Null))?;
    let result = read_home(&dir, NOW);
    fs::remove_dir_all(&dir)?;
    assert_eq!(result.unwrap().compact(), "Codex 89%");
    assert!(read_home(Path::new("relative"), NOW).is_none());
    Ok(())
}

#[test]
#[ignore = "Creates a hidden DirectComposition bar with synthetic usage"]
fn native_notch_owns_one_opaque_row_with_or_without_music() -> anyhow::Result<()> {
    use crate::{
        gfx::Gfx,
        media::Track,
        menubar::{Action, MenuBar, MenuBarWidgets, island::IslandGeometry},
    };
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: The dispatcher remains on its owning test thread until the bar drops.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    let mut look = bar.look.clone().context("initial look")?;
    look.widgets.ultimate = true;
    look.widgets.island = true;
    look.widgets.nook = true;
    look.widgets.plugins = true;
    look.widgets.system_monitor = true;
    look.screen.left = 0;
    look.active_providers = Default::default();
    look.monitor = Some(["CPU 100%", "RAM 96%", "↑ 123 MB/s", "↓ 999 KB/s"].map(str::to_owned));
    look.codex = parse(&recent(json!({"primary":quota(91.,10080)})));
    for scale in [1., 1.25, 1.5, 2.] {
        look.scale = scale;
        look.screen.right = (1920. * scale) as i32;
        for music in [false, true] {
            look.track = music.then(Track::test_fixture);
            for light in [false, true] {
                look.light = light;
                bar.apply_look(&gfx, look.clone())?;
                let area = bar.triggers_span;
                assert!(area.width() > 420. * scale);
                assert!(!IslandGeometry::compact(area, &look).light);
                assert!(bar.codex_span.width() > 0. && bar.codex_span.right <= area.right);
                let mut zones = bar.zones.iter().filter(|z| z.2 == Action::Ultimate("nook"));
                let zone = zones.next().context("one shared hit area")?;
                assert!(zones.next().is_none());
                assert_eq!((zone.0, zone.1), (area.left, area.right));
                assert!(!bar.zones.iter().any(|z| z.2 == Action::Ultimate("control")));
            }
        }
    }
    Ok(())
}
