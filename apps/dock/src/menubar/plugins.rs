//! A single cancellable reader for the primary menu bar and its copies.
//! Only the worker touches disk or locks the scan deadline.

use super::{MenuBar, PLUGINS_CHANGED};
use crate::gfx::Gfx;
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::PostMessageW,
};

const INTERVAL: Duration = Duration::from_secs(5);

/// Take only the space needed by a complete label. Remaining gaps still
/// belong to the mascot. No part of a status label becomes a click target.
pub(super) fn place_label(gaps: &mut [(f32, f32)], width: f32, gap: f32) -> Option<f32> {
    let (left, _) = gaps
        .iter_mut()
        .find(|(left, right)| right - left >= width + 2.0 * gap)?;
    let x = *left + gap;
    *left = x + width;
    Some(x)
}

struct Watch {
    // Dropping this sender wakes the worker even during its five-second wait.
    _cancel: mpsc::Sender<()>,
    updates: Receiver<Vec<String>>,
}

pub(super) struct Feed {
    watch: Option<Watch>,
    // A quick hide/reveal must not bypass the scan interval.
    next: Arc<Mutex<Instant>>,
    pub(super) lines: Vec<String>,
}

impl Default for Feed {
    fn default() -> Self {
        Self {
            watch: None,
            next: Arc::new(Mutex::new(Instant::now())),
            lines: Vec::new(),
        }
    }
}

impl Feed {
    pub(super) fn stop(&mut self) {
        self.watch = None;
    }

    fn start(&mut self, window: isize) {
        if self.watch.is_some() {
            return;
        }
        let (cancel, cancelled) = mpsc::channel();
        let (tx, updates) = mpsc::sync_channel(1);
        let next = Arc::clone(&self.next);
        let spawned = thread::Builder::new()
            .name("menu-plugins".into())
            .spawn(move || {
                poll(
                    &next,
                    &cancelled,
                    tx,
                    INTERVAL,
                    muelle_config::plugins::read,
                    || {
                        // SAFETY: Only a signal, never a pointer. Late messages cannot
                        // deliver a cancelled reader's state to a replacement bar.
                        unsafe {
                            PostMessageW(
                                Some(HWND(window as *mut _)),
                                PLUGINS_CHANGED,
                                WPARAM(0),
                                LPARAM(0),
                            )
                            .is_ok()
                        }
                    },
                );
            });
        match spawned {
            Ok(_) => {
                self.watch = Some(Watch {
                    _cancel: cancel,
                    updates,
                })
            }
            Err(error) => muelle_shell::log::line(&format!("menu bar plugins: {error}")),
        }
    }
}

fn poll(
    next: &Mutex<Instant>,
    cancelled: &Receiver<()>,
    tx: SyncSender<Vec<String>>,
    interval: Duration,
    mut read: impl FnMut() -> Vec<String>,
    mut notify: impl FnMut() -> bool,
) {
    let mut previous = None;
    loop {
        let delay = match next.lock() {
            Ok(deadline) => deadline.saturating_duration_since(Instant::now()),
            Err(_) => return,
        };
        if cancelled.recv_timeout(delay) != Err(RecvTimeoutError::Timeout) {
            return;
        }
        let Ok(mut deadline) = next.lock() else {
            return;
        };
        if *deadline > Instant::now() {
            continue;
        }
        *deadline = Instant::now() + interval;
        drop(deadline);
        let lines = read();
        if previous.as_ref() == Some(&lines) {
            continue;
        }
        match tx.try_send(lines.clone()) {
            Ok(()) if notify() => previous = Some(lines),
            Ok(()) => previous = None,
            Err(mpsc::TrySendError::Disconnected(_)) => return,
            Err(mpsc::TrySendError::Full(_)) => {
                // A failed post must not permanently block later snapshots.
                // Wake the UI for the queued one and retry on the next scan.
                notify();
            }
        }
    }
}

impl MenuBar {
    pub(crate) fn sync_plugins(&mut self) {
        if self.mirror.is_some() {
            return;
        }
        if self.widgets.plugins && (self.shown() || self.mirrors.iter().any(Self::shown)) {
            self.plugins.start(self.hwnd.0 as isize);
        } else {
            self.plugins.stop();
            if !self.widgets.plugins {
                self.plugins.lines.clear();
            }
        }
    }

    pub fn plugins_changed(&mut self, gfx: &Gfx) -> anyhow::Result<()> {
        let Some(watch) = &self.plugins.watch else {
            return Ok(());
        };
        let Ok(lines) = watch.updates.try_recv() else {
            return Ok(());
        };
        self.plugins.lines = lines;
        let Some(mut look) = self.look.clone() else {
            return self.refresh(gfx);
        };
        look.plugins.clone_from(&self.plugins.lines);
        self.apply_look(gfx, look)
    }
}

#[cfg(test)]
mod tests;
