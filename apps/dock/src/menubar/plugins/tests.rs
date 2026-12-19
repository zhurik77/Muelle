use super::*;
use std::sync::mpsc::TryRecvError;

#[test]
fn local_usage_requires_every_notch_preference() {
    let active = MenuBarWidgets {
        ultimate: true,
        plugins: true,
        nook: true,
        island: true,
        island_style: muelle_config::IslandStyle::Notch,
        ..Default::default()
    };
    assert!(codex_allowed(active));
    for disabled in [
        MenuBarWidgets {
            nook_style: muelle_config::NookStyle::Minimal,
            ..active
        },
        MenuBarWidgets {
            plugins: false,
            ..active
        },
        MenuBarWidgets {
            ultimate: false,
            ..active
        },
        MenuBarWidgets {
            island: false,
            ..active
        },
        MenuBarWidgets {
            nook: false,
            ..active
        },
        MenuBarWidgets {
            island_style: muelle_config::IslandStyle::Bubble,
            ..active
        },
    ] {
        assert!(!codex_allowed(disabled));
    }
}

#[test]
fn marker_is_explicit_bounded_and_revocable() -> std::io::Result<()> {
    let dir = std::env::temp_dir().join(format!("muelle-codex-marker-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let file = dir.join("codex-local.on");
    assert!(!enabled_marker(&file));
    for invalid in [
        "",
        "false",
        "ENABLED",
        "enabled\0",
        "enabled\nextra",
        &"enabled ".repeat(9),
    ] {
        std::fs::write(&file, invalid)?;
        assert!(!enabled_marker(&file));
    }
    std::fs::write(&file, " enabled\r\n")?;
    assert!(enabled_marker(&file));
    std::fs::write(&file, format!("enabled{}", " ".repeat(33)))?;
    assert!(!enabled_marker(&file));
    std::fs::remove_file(&file)?;
    assert!(!enabled_marker(&file));
    std::fs::remove_dir(dir)
}

#[test]
fn usage_cache_limits_reads_and_revokes_without_reusing_old_values() {
    let now = Instant::now();
    let cache = Mutex::new(UsageCache::new(now));
    let never = || panic!("unexpected session scan");
    assert_eq!(sample(&cache, false, now, never), None);
    assert_eq!(sample(&cache, true, now, || Some(26)), Some(26));
    assert_eq!(sample(&cache, true, now + INTERVAL, never), Some(26));
    assert_eq!(sample(&cache, false, now + INTERVAL, never), None);
    assert_eq!(sample(&cache, true, now + INTERVAL, never), None);
    assert_eq!(
        sample(&cache, true, now + USAGE_PERIOD, || Some(27)),
        Some(27)
    );
    assert_eq!(sample(&cache, true, now + USAGE_PERIOD * 2, || None), None);
    assert_eq!(
        sample(&cache, true, now + USAGE_PERIOD * 2 + INTERVAL, never),
        None
    );
}

#[test]
fn labels_fit_whole_in_the_first_free_gap() {
    let mut gaps = [(140.0, 280.0), (600.0, 660.0)];
    assert_eq!(place_label(&mut gaps, 60.0, 10.0), Some(150.0));
    assert_eq!(place_label(&mut gaps, 50.0, 10.0), Some(220.0));
    assert_eq!(place_label(&mut gaps, 41.0, 10.0), None);
    assert_eq!(place_label(&mut gaps, 40.0, 10.0), Some(610.0));
    assert_eq!(gaps, [(270.0, 280.0), (650.0, 660.0)]);
}

#[test]
fn crowded_or_reversed_gaps_are_left_untouched() {
    let mut gaps = [(200.0, 110.0), (330.0, 370.0)];
    assert_eq!(place_label(&mut gaps, 26.0, 8.0), None);
    assert_eq!(gaps, [(200.0, 110.0), (330.0, 370.0)]);
}

#[test]
fn worker_only_posts_changed_snapshots_and_stops_on_disconnect() {
    let (stop, cancelled) = mpsc::channel();
    let (tx, rx) = mpsc::sync_channel(1);
    let samples = [
        vec!["UTC 10:00".to_owned()],
        vec!["UTC 10:00".to_owned()],
        vec![],
    ];
    let mut samples = samples.into_iter();
    let mut delivered = Vec::new();
    let mut stop = Some(stop);
    let next = Mutex::new(Instant::now());
    poll(
        &next,
        &cancelled,
        tx,
        Duration::ZERO,
        || {
            samples
                .next()
                .unwrap_or_else(|| panic!("read past cancellation"))
        },
        || {
            delivered.push(rx.try_recv().ok());
            if delivered.len() == 2 {
                drop(stop.take());
            }
            true
        },
    );
    assert_eq!(
        delivered,
        [Some(vec!["UTC 10:00".to_owned()]), Some(vec![])]
    );
    assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));
}

#[test]
fn cancelled_reader_never_opens_files_or_posts() {
    let (stop, cancelled) = mpsc::channel();
    drop(stop);
    let (tx, _rx) = mpsc::sync_channel::<Vec<String>>(1);
    let next = Mutex::new(Instant::now());
    poll(
        &next,
        &cancelled,
        tx,
        INTERVAL,
        || panic!("read while hidden"),
        || panic!("posted while hidden"),
    );
}

#[test]
fn closing_while_waiting_does_not_wait_out_the_interval() -> anyhow::Result<()> {
    let (stop, cancelled) = mpsc::channel();
    let (tx, rx) = mpsc::sync_channel(1);
    let timer = thread::spawn(move || {
        let next = Mutex::new(Instant::now());
        poll(
            &next,
            &cancelled,
            tx,
            INTERVAL,
            || vec![String::from("first")],
            || true,
        );
        next.into_inner().ok()
    });
    assert_eq!(rx.recv_timeout(Duration::from_secs(2))?, ["first"]);
    drop(stop);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(2)),
        Err(RecvTimeoutError::Disconnected)
    );
    let next = timer
        .join()
        .map_err(|_| anyhow::anyhow!("worker panicked"))?;
    assert!(
        next.is_some_and(|next| next > Instant::now()),
        "a quick reveal must reuse the next deadline"
    );
    Ok(())
}

#[test]
fn a_lost_notification_is_retried_without_blocking_or_growing_the_queue() {
    let (stop, cancelled) = mpsc::channel();
    let (tx, rx) = mpsc::sync_channel(1);
    let next = Mutex::new(Instant::now());
    let mut stop = Some(stop);
    let mut attempts = 0;
    let mut reads = 0;
    poll(
        &next,
        &cancelled,
        tx,
        Duration::ZERO,
        || {
            reads += 1;
            assert!(reads <= 2);
            vec![String::from("first")]
        },
        || {
            attempts += 1;
            if attempts == 1 {
                return false;
            }
            assert_eq!(rx.try_recv().ok(), Some(vec![String::from("first")]));
            assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
            drop(stop.take());
            true
        },
    );
    assert_eq!(attempts, 2);
}

#[test]
#[ignore = "Hidden compositor fixture with synthetic plugin labels; no plugin files read"]
fn native_labels_leave_system_controls_and_the_island_in_place() -> anyhow::Result<()> {
    use super::super::MenuBarWidgets;
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: A dispatcher local to this test's thread, kept until the bar drops.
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
    look.widgets.plugins = true;
    look.screen.left = 0;
    look.screen.right = 3840;
    look.app_name = "Finder".to_owned();
    look.monitor = Some(["CPU 1%", "RAM 48%", "↑ 0 KB/s", "↓ 1 KB/s"].map(str::to_owned));
    for scale in [1.0, 1.5, 2.0] {
        look.scale = scale;
        look.plugins.clear();
        bar.apply_look(&gfx, look.clone())?;
        let zones = bar.zones.clone();
        let free = bar.walk_span;
        look.plugins = vec!["UTC 10:00".to_owned(), "Build OK".to_owned()];
        bar.apply_look(&gfx, look.clone())?;
        assert!(bar.zones == zones);
        assert!(bar.walk_span.left > free.left && bar.walk_span.right == free.right);
        assert!(bar.plugins.watch.is_none());
    }
    Ok(())
}
