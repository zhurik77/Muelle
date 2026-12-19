use super::*;
use crate::spectrum::{Frame, PERIOD, RETRY, RETRY_CAP, STALE, Shared, Watch, run};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
    mpsc,
};
use windows::Win32::Media::Audio::IAudioCaptureClient_Impl;

fn header(tag: u16, bits: u16) -> WAVEFORMATEX {
    let align = 2 * bits / 8;
    WAVEFORMATEX {
        wFormatTag: tag,
        nChannels: 2,
        nSamplesPerSec: 48_000,
        nAvgBytesPerSec: 48_000 * u32::from(align),
        nBlockAlign: align,
        wBitsPerSample: bits,
        cbSize: 0,
    }
}

fn parse(base: WAVEFORMATEX) -> Option<Format> {
    assert_eq!(base.cbSize as usize, 0);
    // SAFETY: The header lives throughout the call and declares no trailing bytes.
    unsafe { Format::read(&base) }
}

#[test]
fn shared_mix_decodes_pcm_and_float_stereo() -> Result<(), &'static str> {
    for (tag, bits, bytes) in [
        (1, 8, &[128, 0][..]),
        (1, 16, &[0, 0, 0, 128]),
        (1, 24, &[0, 0, 0, 0, 0, 128]),
        (1, 32, &[0, 0, 0, 0, 0, 0, 0, 128]),
        (3, 32, &[0, 0, 0, 0, 0, 0, 128, 191]),
    ] {
        let format = parse(header(tag, bits)).ok_or("format")?;
        assert_eq!(format.rate, 48_000);
        assert_eq!(format.mono(bytes), -0.5);
    }
    let float = parse(header(3, 32)).ok_or("float")?;
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(float.mono(&value.to_le_bytes().repeat(2)), 0.0);
    }
    assert_eq!(float.mono(&4.0f32.to_le_bytes().repeat(2)), 1.0);
    let double = parse(header(3, 64)).ok_or("double")?;
    assert_eq!(double.mono(&(-0.75f64).to_le_bytes().repeat(2)), -0.75);
    Ok(())
}

#[test]
fn extensible_mix_accepts_only_supported_subtypes_and_valid_sizes() {
    let extended = |sub, bits, valid| {
        let ext = WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX {
                cbSize: 22,
                ..header(0xfffe, bits)
            },
            Samples: windows::Win32::Media::Audio::WAVEFORMATEXTENSIBLE_0 {
                wValidBitsPerSample: valid,
            },
            SubFormat: GUID::from_u128(sub),
            ..Default::default()
        };
        // SAFETY: The extension and base header live throughout the call.
        unsafe { Format::read(std::ptr::from_ref(&ext).cast()) }
    };
    let pcm = 0x00000001_0000_0010_8000_00aa00389b71;
    let float = 0x00000003_0000_0010_8000_00aa00389b71;
    assert!(extended(float, 32, 32).is_some());
    assert!(extended(pcm, 32, 24).is_some());
    assert!(extended(pcm, 24, 20).is_some());
    assert!(extended(pcm, 16, 20).is_none());
    assert!(extended(float, 24, 24).is_none());
    assert!(extended(0, 32, 32).is_none());
    assert!(parse(header(0xfffe, 32)).is_none());
}

#[test]
fn rejects_malformed_headers_before_accessing_packet_samples() {
    let base = header(1, 16);
    for bad in [
        header(99, 16),
        header(1, 20),
        header(3, 16),
        WAVEFORMATEX {
            nBlockAlign: 2,
            ..base
        },
        WAVEFORMATEX {
            nChannels: 0,
            ..base
        },
        WAVEFORMATEX {
            nChannels: 256,
            ..base
        },
        WAVEFORMATEX {
            nSamplesPerSec: 0,
            ..base
        },
        WAVEFORMATEX {
            nSamplesPerSec: u32::MAX,
            ..base
        },
    ] {
        assert!(parse(bad).is_none());
    }
}

#[test]
fn silent_packets_never_dereference_data_and_bad_lengths_are_rejected() -> Result<(), &'static str>
{
    let format = parse(header(1, 16)).ok_or("format")?;
    let bytes = [0u8, 0, 0, 128];
    let mut samples = Vec::new();
    let mut push = |v| samples.push(v);
    let null = std::ptr::null();
    // SAFETY: One frame of actual data, or null which must not be dereferenced.
    unsafe {
        assert!(format.feed(bytes.as_ptr(), 1, 1, 0, &mut push).is_some());
        assert!(
            format
                .feed(null, 3, 4, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32, &mut push)
                .is_some()
        );
        assert!(format.feed(null, 1, 4, 0, &mut push).is_none());
        assert!(format.feed(null, u32::MAX, 4, 2, &mut push).is_none());
    }
    assert_eq!(samples, [-0.5, 0.0, 0.0, 0.0]);
    Ok(())
}

#[test]
fn worker_debounces_frames_and_reopens_a_lost_device() {
    let mut opens = 0;
    let open = || {
        opens += 1;
        let mut frames = match opens {
            1 => vec![[0; 24], [7; 24], [7; 24]],
            _ => vec![[4; 24]],
        }
        .into_iter();
        Some(move || frames.next())
    };
    let frame = Shared::default();
    let mut published = Vec::new();
    let mut delays = Vec::new();
    run(
        &frame,
        open,
        || {
            published.push(
                frame
                    .latest
                    .try_lock()
                    .unwrap_or_else(|_| panic!("callback holds lock"))
                    .as_ref()
                    .map(|(_, frame)| *frame)
                    .unwrap_or_default(),
            )
        },
        |delay| {
            delays.push(delay);
            delays.len() < 5
        },
    );
    assert_eq!(opens, 2);
    assert_eq!(delays, [PERIOD, PERIOD, PERIOD, RETRY, PERIOD]);
    assert_eq!(published.len(), 4);
    assert!(published[0].available);
    assert_eq!(published[1].bands, [7; 24]);
    assert_eq!(published[2], Frame::default());
    assert_eq!(published[3].bands, [4; 24]);
}

#[test]
fn offline_backoff_is_capped_and_does_not_notify_for_empty_frames() {
    let mut delays = Vec::new();
    run(
        &Shared::default(),
        || None::<fn() -> Option<[u8; 24]>>,
        || panic!("duplicate notification"),
        |delay| {
            delays.push(delay);
            delays.len() < 40
        },
    );
    assert!(PERIOD.as_nanos() * 30 >= 1_000_000_000);
    assert_eq!(delays[0], RETRY);
    assert_eq!(delays[1], RETRY * 2);
    assert_eq!(delays[39], RETRY_CAP);
}

#[test]
fn dropping_a_watch_wakes_the_worker_without_any_capture() {
    let (notify, wake) = mpsc::channel();
    let watch = Watch::spawn(
        |_| Some(|| Some([42; 24])),
        move || {
            let _ = notify.send(());
        },
    )
    .unwrap_or_else(|| panic!("thread unavailable"));
    assert!(wake.recv_timeout(Duration::from_secs(2)).is_ok());
    assert_eq!(watch.frame().bands, [42; 24]);
    drop(watch);
    assert_eq!(
        wake.recv_timeout(Duration::from_secs(2)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
}

#[test]
fn unchanged_samples_stay_fresh_and_stalled_samples_expire() {
    let state = Shared::default();
    let frame = Frame {
        bands: [10; 24],
        available: true,
    };
    let start = Instant::now();
    assert!(state.publish(frame, start));
    assert!(!state.publish(frame, start + PERIOD));
    assert_eq!(state.frame(start + STALE), frame);
    assert_eq!(state.frame(start + STALE + PERIOD), Frame::default());
    assert!(state.publish(frame, start + STALE + PERIOD));
}

#[test]
fn stuck_read_never_blocks_drop_or_sends_a_late_notification() -> Result<(), &'static str> {
    let (active, started) = mpsc::channel();
    let (release, stalled) = mpsc::channel();
    let (signal, events) = mpsc::channel();
    let (finished, exited) = mpsc::channel::<()>();
    let reads = Arc::new(AtomicU32::new(0));
    let count = reads.clone();
    let mut stalled = Some(stalled);
    let watch = Watch::spawn(
        move |_| {
            let stalled = stalled.take()?;
            let active = active.clone();
            let count = count.clone();
            let finished = finished.clone();
            Some(move || {
                count.fetch_add(1, Ordering::SeqCst);
                let _ = active.send(());
                let _ = stalled.recv_timeout(Duration::from_secs(3));
                let _ = &finished;
                Some([51; 24])
            })
        },
        move || {
            let _ = signal.send(());
        },
    )
    .ok_or("spawn")?;
    started
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "not running")?;
    let start = Instant::now();
    drop(watch);
    assert!(start.elapsed() < Duration::from_secs(1));
    let _ = release.send(());
    assert_eq!(
        exited.recv_timeout(Duration::from_secs(2)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    Ok(())
}

#[test]
fn stop_during_open_prevents_the_first_read() {
    let state = Shared::default();
    run(
        &state,
        || {
            state.stop();
            Some(|| -> Option<[u8; 24]> { panic!("capture after cancellation") })
        },
        || panic!("notification after cancellation"),
        |_| panic!("unexpected retry"),
    );
}

// A synthetic in-process client exercises the real packet/release protocol
// without opening an endpoint or reading any audio from the PC.
#[windows::core::implement(IAudioCaptureClient)]
struct Tone {
    stereo: Vec<u8>,
    releases: Arc<AtomicU32>,
    cancel_on_buffer: Option<Arc<Shared>>,
}

impl IAudioCaptureClient_Impl for Tone_Impl {
    fn GetBuffer(
        &self,
        data: *mut *mut u8,
        frames: *mut u32,
        flags: *mut u32,
        _: *mut u64,
        _: *mut u64,
    ) -> windows::core::Result<()> {
        // SAFETY: Called by packet() with three live output locations.
        // The vector is fixed for the lifetime of the client.
        unsafe {
            *data = self.stereo.as_ptr().cast_mut();
            *frames = self.GetNextPacketSize()?;
            *flags = 0;
        }
        if let Some(state) = &self.cancel_on_buffer {
            state.stop();
        }
        Ok(())
    }

    fn ReleaseBuffer(&self, count: u32) -> windows::core::Result<()> {
        self.releases.fetch_add(count, Ordering::SeqCst);
        Ok(())
    }

    fn GetNextPacketSize(&self) -> windows::core::Result<u32> {
        Ok(if self.releases.load(Ordering::SeqCst) == 0 {
            4096
        } else {
            0
        })
    }
}

fn synthetic(capacity: u32, interrupt: bool) -> Result<(Pump, Arc<AtomicU32>), &'static str> {
    let state = Arc::new(Shared::default());
    let releases = Arc::new(AtomicU32::new(0));
    let stereo = (0..4096)
        .flat_map(|i| {
            let value = (std::f32::consts::TAU * 960. * i as f32 / 48_000.).sin();
            value.to_le_bytes().repeat(2)
        })
        .collect();
    let client = Tone {
        stereo,
        releases: releases.clone(),
        cancel_on_buffer: interrupt.then(|| state.clone()),
    };
    let format = parse(header(3, 32)).ok_or("format")?;
    Ok((Pump::new(client.into(), format, capacity, state), releases))
}

#[test]
fn loopback_packet_becomes_a_frequency_peak_and_fades_without_further_packets()
-> Result<(), &'static str> {
    let (mut pump, releases) = synthetic(4800, false)?;
    let bands = pump.poll().ok_or("missing frame")?;
    let peak = bands
        .iter()
        .enumerate()
        .max_by_key(|(_, value)| *value)
        .ok_or("no peak")?;
    assert_eq!(peak.0, 12);
    assert!(*peak.1 > 240);
    for _ in 0..10 {
        pump.poll().ok_or("offline")?;
    }
    assert_eq!(pump.poll(), Some([0; 24]));
    assert_eq!(releases.load(Ordering::SeqCst), 4096);
    Ok(())
}

#[test]
fn oversized_packet_is_released_before_reopening() -> Result<(), &'static str> {
    let (mut pump, releases) = synthetic(2048, false)?;
    assert!(pump.poll().is_none());
    assert_eq!(releases.load(Ordering::SeqCst), 4096);
    Ok(())
}

#[test]
fn cancelled_buffer_is_returned_without_reading_samples() -> Result<(), &'static str> {
    let (mut pump, releases) = synthetic(4800, true)?;
    assert!(pump.poll().is_none());
    assert_eq!(pump.quiet, pump.format.rate);
    assert_eq!(releases.load(Ordering::SeqCst), 4096);
    Ok(())
}
