use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn panel_only_and_no_session_by_default() {
    assert!(!allowed("main"));
    assert!(!allowed("center-other"));
    assert!(allowed("center"));
    assert!(Spectrum::default().0.lock().is_ok_and(|s| s.is_none()));
}

#[test]
fn stop_on_expiry_and_permission_revocation() {
    let frame = Frame {
        bands: [23; 24],
        available: true,
    };
    let count = Arc::new(AtomicUsize::new(0));
    let runs = count.clone();
    let mut lease = Lease::default();
    let start = Instant::now();
    for (time, permission, expected) in [
        (0, false, "off"),
        (1000, true, "ready"),
        (1100, true, "ready"),
        (2000, false, "off"),
    ] {
        let tx = runs.clone();
        let data = lease.read(
            start + Duration::from_millis(time),
            || permission,
            || {
                tx.fetch_add(1, Ordering::Relaxed);
                Some(move || frame)
            },
        );
        assert_eq!(data.status, expected);
        assert_eq!(data.bands, if permission { [23; 24] } else { [0; 24] });
    }
    assert!(lease.source.is_none());
    assert_eq!(count.load(Ordering::Relaxed), 1);
}

#[test]
fn a_closed_or_stalled_panel_releases_the_audio_stream() {
    let state = Arc::new(Mutex::new(Reading::default()));
    let (_tx, rx) = mpsc::sync_channel(1);
    let mut polls = 0;
    run(rx, state, Duration::from_millis(8), || {
        polls += 1;
        Reading::default()
    });
    assert_eq!(polls, 1);
}

#[test]
fn device_errors_do_not_publish_old_levels() {
    let mut lease = Lease::<fn() -> Frame>::default();
    let data = lease.read(Instant::now(), || true, || None);
    assert_eq!(data.status, "unavailable");
    assert_eq!(data.bands, [0; 24]);
    let data = lease.read(
        Instant::now() + Duration::from_secs(2),
        || true,
        || Some(Frame::default),
    );
    assert_eq!(data.status, "unavailable");
}
