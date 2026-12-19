//! Optional spectrum of the default audio output. A single worker owns WASAPI
//! and the FFT. Only the current 24 display levels cross the thread boundary.

mod analyzer;
mod capture;

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const PERIOD: Duration = Duration::from_nanos(33_333_334);
const RETRY: Duration = Duration::from_millis(500);
const RETRY_CAP: Duration = Duration::from_secs(8);
const STALE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub bands: [u8; 24],
    /// False while the endpoint is unavailable. Silence is a valid frame.
    pub available: bool,
}

#[derive(Default)]
struct Shared {
    latest: Mutex<Option<(Instant, Frame)>>,
    stopped: AtomicBool,
}

impl Shared {
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn frame(&self, now: Instant) -> Frame {
        self.latest
            .lock()
            .ok()
            .and_then(|sample| *sample)
            .filter(|(at, _)| now.saturating_duration_since(*at) < STALE)
            .map(|(_, frame)| frame)
            .unwrap_or_default()
    }

    fn publish(&self, frame: Frame, now: Instant) -> bool {
        let Ok(mut latest) = self.latest.lock() else {
            return false;
        };
        let previous = latest.replace((now, frame));
        match previous {
            Some((at, old)) => {
                old != frame || (frame.available && now.saturating_duration_since(at) >= STALE)
            }
            None => frame.available,
        }
    }
}

pub struct Watch {
    state: Arc<Shared>,
    stop: mpsc::Sender<()>,
    // A stalled native worker must not keep the UI callback alive.
    _notify: Arc<dyn Fn() + Send + Sync>,
}

impl Watch {
    /// Create only while visualization is enabled. The callback runs on the
    /// worker and should post an asynchronous wake-up without blocking it.
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        Self::spawn(capture::open, notify)
    }

    fn spawn<R: FnMut() -> Option<[u8; 24]>>(
        mut open: impl FnMut(Arc<Shared>) -> Option<R> + Send + 'static,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Option<Self> {
        let state = Arc::new(Shared::default());
        let latest = state.clone();
        let callback = Arc::new(notify);
        let weak = Arc::downgrade(&callback);
        let (stop, wake) = mpsc::channel();
        thread::Builder::new()
            .name("output-spectrum".into())
            .spawn(move || {
                let Some(_apartment) = capture::Apartment::enter() else {
                    return;
                };
                run(
                    &latest,
                    || open(latest.clone()),
                    || {
                        if let Some(notify) = weak.upgrade()
                            && !latest.stopped()
                        {
                            notify();
                        }
                    },
                    |delay| {
                        matches!(
                            wake.recv_timeout(delay),
                            Err(mpsc::RecvTimeoutError::Timeout)
                        )
                    },
                );
            })
            .ok()?;
        Some(Self {
            state,
            stop,
            _notify: callback,
        })
    }

    #[must_use]
    pub fn frame(&self) -> Frame {
        self.state.frame(Instant::now())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // A driver can block inside WASAPI. Never wait for it on the UI
        // thread. The worker releases its own COM objects when the call returns.
        self.state.stop();
        let _ = self.stop.send(());
    }
}

fn run<R: FnMut() -> Option<[u8; 24]>>(
    latest: &Shared,
    mut open: impl FnMut() -> Option<R>,
    mut notify: impl FnMut(),
    mut wait: impl FnMut(Duration) -> bool,
) {
    let mut source = None;
    let mut retry = RETRY;
    while !latest.stopped() {
        if source.is_none() {
            source = open();
            if latest.stopped() {
                return;
            }
        }
        let (frame, delay) = match source.as_mut().and_then(|read| read()) {
            Some(bands) => {
                retry = RETRY;
                (
                    Frame {
                        bands,
                        available: true,
                    },
                    PERIOD,
                )
            }
            None => {
                source = None;
                let delay = retry;
                retry = (retry * 2).min(RETRY_CAP);
                (Frame::default(), delay)
            }
        };
        if latest.stopped() {
            return;
        }
        if latest.publish(frame, Instant::now()) && !latest.stopped() {
            notify();
        }
        // Wait after each read. A slow endpoint must never trigger a burst
        // of catch-up frames, and shutdown interrupts even the longest retry.
        if !wait(delay) {
            return;
        }
    }
}
