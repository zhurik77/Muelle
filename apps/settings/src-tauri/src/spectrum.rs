//! Scope the output meter to an actively displayed media pane. The panel only
//! receives quantized levels. Its renderer can disappear without a close event.
use muelle_shell::spectrum::{Frame, Watch};
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, serde::Serialize)]
pub struct Reading {
    status: &'static str,
    bands: [u8; 24],
}
impl Default for Reading {
    fn default() -> Self {
        Self {
            status: "unavailable",
            bands: [0; 24],
        }
    }
}

struct Lease<S> {
    source: Option<S>,
    next_check: Option<Instant>,
    enabled: bool,
}
impl<S> Default for Lease<S> {
    fn default() -> Self {
        Self {
            source: None,
            next_check: None,
            enabled: false,
        }
    }
}
impl<S: Fn() -> Frame> Lease<S> {
    fn read(
        &mut self,
        now: Instant,
        permitted: impl FnOnce() -> bool,
        create: impl FnOnce() -> Option<S>,
    ) -> Reading {
        if self.next_check.is_none_or(|t| t <= now) {
            self.enabled = permitted();
            self.next_check = Some(now + Duration::from_millis(600));
            if !self.enabled {
                self.source = None;
            } else if self.source.is_none() {
                self.source = create();
            }
        }
        if !self.enabled {
            return Reading {
                status: "off",
                ..Reading::default()
            };
        }
        match self.source.as_ref().map(|read| read()) {
            Some(frame) if frame.available => Reading {
                status: "ready",
                bands: frame.bands,
            },
            _ => Reading::default(),
        }
    }
}

type Shared = Arc<Mutex<Reading>>;
struct Client {
    latest: Shared,
    pulse: mpsc::SyncSender<()>,
}
fn run(rx: mpsc::Receiver<()>, latest: Shared, idle: Duration, mut read: impl FnMut() -> Reading) {
    loop {
        let next = read();
        let Ok(mut current) = latest.lock() else {
            break;
        };
        *current = next;
        drop(current);
        if rx.recv_timeout(idle).is_err() {
            break;
        }
    }
}

impl Client {
    fn new() -> Result<Self, String> {
        let latest = Shared::default();
        let state = latest.clone();
        let (pulse, rx) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("spectrum-panel".into())
            .spawn(move || {
                let mut lease = Lease::default();
                run(rx, state, Duration::from_millis(900), || {
                    lease.read(
                        Instant::now(),
                        || super::get_config().audio_spectrum,
                        || Watch::new(|| {}).map(|w| move || w.frame()),
                    )
                });
            })
            .map_err(|_| "worker".to_owned())?;
        Ok(Self { latest, pulse })
    }
    fn sample(&self) -> Option<Reading> {
        if matches!(self.pulse.try_send(()), Err(TrySendError::Disconnected(_))) {
            return None;
        }
        self.latest.lock().ok().map(|value| *value)
    }
}

#[derive(Default)]
pub struct Spectrum(Mutex<Option<Client>>);

fn allowed(label: &str) -> bool {
    label == "center"
}

#[tauri::command]
pub fn spectrum_frame(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Spectrum>,
) -> Result<Reading, String> {
    if !allowed(window.label()) {
        return Err("window".into());
    }
    let mut slot = state.0.lock().map_err(|_| "worker".to_owned())?;
    if let Some(frame) = slot.as_ref().and_then(Client::sample) {
        return Ok(frame);
    }
    *slot = Some(Client::new()?);
    Ok(Reading::default())
}

#[cfg(test)]
mod tests;
