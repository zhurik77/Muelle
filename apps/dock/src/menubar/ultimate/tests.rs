use super::*;

#[test]
fn configured_idle_notch_uses_the_requested_width() {
    let style = muelle_config::NookStyle::Compact;
    assert_eq!(max_notch(style, true), COMPACT);
    assert_eq!(max_notch(style, false), IDLE);
    assert_eq!(max_notch(muelle_config::NookStyle::Minimal, true), IDLE);
    assert_eq!(max_notch(muelle_config::NookStyle::Full, true), FULL);
}
use crate::{media::Track, menubar::MenuBarWidgets};
use anyhow::Context;

#[test]
fn clock_plugin_moves_as_a_whole_only_when_a_time_is_present() {
    for line in ["UTC 00:00", "New York 23:59", "GMT+3 08:05"] {
        assert!(clock_label(line));
    }
    for line in [
        "",
        "UTC",
        "UTC 24:00",
        "UTC 01:60",
        "00:00",
        "A 1:55",
        "A 12:ab",
        "A 12:30 AM",
    ] {
        assert!(!clock_label(line));
    }
}

#[test]
fn notch_is_centered_and_never_steals_an_occupied_span() -> Result<()> {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mid = 600.0 * scale;
        let mut gaps = vec![(125.0 * scale, 930.0 * scale)];
        let span = reserve_notch(&mut gaps, mid, scale, true).context("full notch")?;
        assert_eq!(span.left + span.right, mid * 2.0);
        assert_eq!(
            gaps,
            [(125.0 * scale, span.left), (span.right, 930.0 * scale)]
        );
        let saved = gaps.clone();
        assert!(reserve_notch(&mut gaps, mid, scale, false).is_none());
        assert_eq!(gaps, saved);
        let mut narrow = vec![(mid - 110.0 * scale, mid + 110.0 * scale)];
        let compact = reserve_notch(&mut narrow, mid, scale, true).context("compact notch")?;
        assert!(compact.width() < span.width());
        assert!(compact.width() >= 150.0 * scale);
    }
    Ok(())
}

#[test]
fn idle_notch_survives_when_separate_indicators_are_enabled() -> Result<()> {
    let room = Span {
        left: 260.0,
        right: 1320.0,
    };
    let idle = notch_in(room, 900.0, 1.0, false).context("idle notch")?;
    assert_eq!(idle.width(), IDLE);
    let full = notch_in(room, 900.0, 1.0, true).context("full notch")?;
    assert_eq!(full.width(), FULL);
    assert!(notch_in(room, 1300.0, 1.0, false).is_none());
    Ok(())
}

#[test]
fn hover_uses_exclusive_edges_and_skips_native_controls() {
    let zones = [
        (0.0, 40.0, Action::SystemMenu),
        (40.0, 95.0, Action::Ultimate("windows")),
        (95.0, 175.0, Action::Ultimate("settings")),
        (200.0, 225.0, Action::QuickSettings),
        (250.0, 270.0, Action::Notifications),
    ];
    assert_eq!(hover_at(&zones, 20.0), None);
    assert_eq!(hover_at(&zones, 40.0), Some((40.0, 95.0)));
    assert_eq!(hover_at(&zones, 95.0), Some((95.0, 175.0)));
    assert_eq!(hover_at(&zones, 175.0), None);
    assert_eq!(hover_at(&zones, 205.0), Some((200.0, 225.0)));
    assert_eq!(hover_at(&zones, 265.0), Some((250.0, 270.0)));
}

#[test]
fn rows_never_show_half_a_pair_or_overflow_their_slot() {
    assert_eq!(reading_count(&[60., 55., 73., 70.], 340., 1.), 4);
    assert_eq!(reading_count(&[60., 55., 73., 70.], 160., 1.), 2);
    assert_eq!(reading_count(&[60., 55., 73., 70.], 60., 1.), 0);
    assert_eq!(reading_count(&[60., 55., 73., 700.], 340., 1.), 2);
    assert_eq!(reading_count(&[400., 55., 73., 70.], 340., 1.), 0);
}

#[test]
#[ignore = "Hidden native menu bar with synthetic monitor, clock and music"]
fn native_ultimate_bar_layout_at_multiple_scales() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: Own the queue for this test thread until its compositor drops.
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
    look.widgets.system_monitor = true;
    look.widgets.plugins = true;
    look.widgets.notifications = true;
    look.language = Language::Ru;
    look.screen.left = 0;
    look.app_name = "Очень длинное название приложения".repeat(4);
    look.clock = "Вс 19 дек. 23:59".to_owned();
    look.monitor = Some(["CPU 100%", "RAM 100%", "↑ 100 MB/s", "↓ 999 KB/s"].map(str::to_owned));
    look.plugins = vec!["UTC 10:00".to_owned(), "Build OK".to_owned()];
    look.active_providers = Default::default();
    for scale in [1.0, 1.25, 1.5, 2.0] {
        look.scale = scale;
        for width in [720, 1024, 1920] {
            look.screen.right = (width as f32 * scale) as i32;
            for music in [false, true] {
                look.track = music.then(Track::test_fixture);
                look.light = !music;
                bar.apply_look(&gfx, look.clone())?;
                let mut zones = bar.zones.clone();
                zones.sort_by(|a, b| a.0.total_cmp(&b.0));
                assert!(zones.windows(2).all(|p| p[0].1 <= p[1].0), "{zones:?}");
                let has = |action| zones.iter().any(|z| z.2 == action);
                assert!(has(Action::Notifications) && has(Action::QuickSettings));
                if width >= 1024 {
                    assert!(has(Action::Ultimate("plugins")));
                }
                if !music {
                    let notch = zones
                        .iter()
                        .find(|z| z.2 == Action::Ultimate("control"))
                        .context("notch")?;
                    assert_eq!(notch.0 + notch.1, look.screen.right as f32);
                } else {
                    let island = bar.triggers_span;
                    assert!(island.width() > 0.0);
                    assert!(
                        zones
                            .iter()
                            .all(|z| z.1 <= island.left || z.0 >= island.right)
                    );
                }
                if width == 1920 {
                    for target in ["windows", "spaces", "settings", "control"] {
                        assert!(
                            has(Action::Ultimate(target)),
                            "{target} missing in {zones:?}"
                        );
                    }
                    let zone = zones
                        .iter()
                        .find(|z| z.2 == Action::Ultimate("windows"))
                        .context("menu")?;
                    let center = (zone.0 + zone.1) / 2.0;
                    let hover = &mut bar.menu_hover;
                    assert!(hover.update(&zones, Some(center))?);
                    let visual = &hover.shape.as_ref().context("hover layer")?.0;
                    assert_eq!(visual.Opacity()?, 1.0);
                    let retained = visual.clone();
                    assert!(!hover.update(&zones, Some(center + 1.0))?);
                    assert_eq!(hover.shape.as_ref().context("same layer")?.0, retained);
                    assert!(!hover.update(&zones, None)?);
                    assert_eq!(retained.Opacity()?, 0.0);
                }
            }
        }
    }
    look.widgets.island = false;
    look.track = None;
    look.monitor = None;
    bar.apply_look(&gfx, look)?;
    assert!(!bar.zones.iter().any(|z| z.2 == Action::Ultimate("control")));
    let mut legacy = bar.look.clone().context("legacy look")?;
    legacy.widgets.ultimate = false;
    bar.apply_look(&gfx, legacy)?;
    assert!(bar.menu_hover.shape.is_none());
    assert!(!bar.zones.iter().any(|z| matches!(z.2, Action::Ultimate(_))));
    assert!(!bar.visible);
    Ok(())
}
