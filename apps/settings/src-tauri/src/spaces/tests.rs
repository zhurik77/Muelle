use super::*;

fn target() -> Target {
    Target {
        hwnd: 125,
        pid: 891,
        started: 133510910158232089,
    }
}

fn placement() -> Placement {
    Placement {
        target: target(),
        rect: Bounds {
            left: -1800,
            top: 10,
            right: -300,
            bottom: 900,
        },
        maximized: false,
    }
}

fn layout() -> Layout {
    Layout {
        name: "Работа".to_owned(),
        windows: vec![placement()],
    }
}

#[test]
fn target_key_requires_same_window_process_and_process_start_time() {
    let a = target();
    for b in [
        Target { hwnd: 126, ..a },
        Target { pid: 892, ..a },
        Target {
            started: a.started + 1,
            ..a
        },
    ] {
        assert_ne!(a.key(), b.key());
    }
    assert!(select(&[a], &[a.key()]).is_ok());
    assert_eq!(select(&[a], &[]), Err("empty"));
    assert_eq!(select(&[a], &[a.key(), a.key()]), Err("selection"));
    assert_eq!(select(&[a], &["125".to_owned()]), Err("stale"));
    assert_eq!(select(&[], &[a.key()]), Err("stale"));
    assert_eq!(select(&[a], &["1".repeat(43)]), Err("selection"));
    assert_eq!(
        select(&[a], &vec![a.key(); MAX_WINDOWS + 1]),
        Err("selection")
    );
    let b = Target { hwnd: 126, ..a };
    assert_eq!(select(&[a, b], &[b.key(), a.key()]), Ok(vec![a, b]));
}

#[test]
fn names_and_saved_targets_are_validated() {
    assert_eq!(clean_name(" Работа "), Ok("Работа"));
    for label in ["", "  ", "x\ny", "a\u{202e}b", &"ю".repeat(41)] {
        assert_eq!(clean_name(label), Err("name"));
    }
    let item = layout();
    assert!(valid_layouts(std::slice::from_ref(&item)));
    assert!(!valid_layouts(&[item.clone(), item.clone()]));
    assert!(!valid_layouts(&[Layout {
        windows: vec![],
        ..item.clone()
    }]));
    assert!(!valid_layouts(&[Layout {
        windows: vec![placement(); 2],
        ..item.clone()
    }]));
    assert!(!valid_layouts(&[Layout {
        windows: vec![Placement {
            target: Target { pid: 0, ..target() },
            ..placement()
        }],
        ..item
    }]));
}

#[test]
fn monitor_removal_recovers_a_reachable_window_and_keeps_connected_displays() {
    let secondary = Bounds {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
    };
    let primary = Bounds {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 720,
    };
    let rect = placement().rect;
    assert_eq!(rect.reachable(&[primary, secondary]), Some(rect));
    assert_eq!(rect.reachable(&[primary]), Some(primary));
    assert_eq!(rect.reachable(&[]), None);
    assert!(
        !Bounds {
            left: i32::MIN,
            ..rect
        }
        .valid()
    );
    assert!(
        !Bounds {
            right: rect.left,
            ..rect
        }
        .valid()
    );
}

#[test]
fn store_round_trip_has_no_captions_or_paths_and_keeps_broken_files() -> Result<(), String> {
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("muelle-spaces-test-{}-{id}", std::process::id()));
    let file = dir.join("spaces.json");
    let store = storage::Store::new(file.clone());
    assert!(store.read()?.is_empty());
    let saved = store.add(layout())?;
    assert_eq!(saved[0].count, 1);
    let json = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    assert!(!json.contains("title") && !json.contains("app_id"));
    assert_eq!(store.read()?[0].windows[0].target, target());
    assert!(matches!(store.add(layout()), Err("duplicate")));
    assert!(matches!(
        store.add(Layout {
            name: "РАБОТА".into(),
            ..layout()
        }),
        Err("duplicate")
    ));
    assert_eq!(store.summaries()?[0].name, "Работа");
    assert!(matches!(store.remove("Unknown"), Err("missing")));
    assert!(store.remove("Работа")?.is_empty());
    assert!(store.read()?.is_empty());
    std::fs::write(&file, "{").map_err(|e| e.to_string())?;
    assert!(matches!(store.add(layout()), Err("storage")));
    assert_eq!(
        std::fs::read_to_string(&file).map_err(|e| e.to_string())?,
        "{"
    );
    std::fs::remove_file(file).map_err(|e| e.to_string())?;
    std::fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}
