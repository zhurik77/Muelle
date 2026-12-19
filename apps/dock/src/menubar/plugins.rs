//! A single cancellable reader for the primary menu bar and its copies.
//! Only the worker touches disk or locks the scan deadline.

use super::{MenuBar, MenuBarWidgets, PLUGINS_CHANGED, codex_usage};
use crate::gfx::Gfx;
use std::{
    io::Read,
    path::Path,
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
const USAGE_PERIOD: Duration = Duration::from_secs(30);

fn codex_allowed(widgets: MenuBarWidgets) -> bool {
    widgets.plugins
        && widgets.ultimate
        && widgets.nook
        && widgets.nook_style != muelle_config::NookStyle::Minimal
        && widgets.island
        && widgets.island_style == muelle_config::IslandStyle::Notch
}

// Neither installing a plugin nor enabling ordinary labels grants access to
// Codex counters. An absent, redirected, malformed or oversized opt-in is off.
fn enabled_marker(path: &Path) -> bool {
    if !codex_usage::local_home(path)
        || !path
            .ancestors()
            .skip(1)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .all(codex_usage::ordinary_dir)
    {
        return false;
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(OPEN_REPARSE_POINT);
    }
    let Ok(file) = options.open(path) else {
        return false;
    };
    const LIMIT: u64 = 32;
    let Ok(meta) = file.metadata() else {
        return false;
    };
    if !meta.is_file() || meta.len() > LIMIT || codex_usage::linked(&meta) {
        return false;
    }
    let mut text = String::new();
    matches!(file.take(LIMIT + 1).read_to_string(&mut text), Ok(size) if size <= LIMIT as usize)
        && text.trim() == "enabled"
}

struct UsageCache<T> {
    next: Instant,
    value: Option<T>,
}

impl<T> UsageCache<T> {
    fn new(now: Instant) -> Self {
        Self {
            next: now,
            value: None,
        }
    }
}

// Only workers touch this cache. Hold the lock across a scan so a quick
// hide/reveal cannot launch a second session reader in parallel.
fn sample<T: Clone>(
    cache: &Mutex<UsageCache<T>>,
    enabled: bool,
    now: Instant,
    read: impl FnOnce() -> Option<T>,
) -> Option<T> {
    let mut cache = cache.lock().ok()?;
    if !enabled {
        cache.value = None;
    } else if now >= cache.next {
        cache.next = now + USAGE_PERIOD;
        cache.value = read();
    }
    cache.value.clone()
}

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
    codex_allowed: bool,
    updates: Receiver<(Vec<String>, Option<codex_usage::Usage>)>,
}

pub(super) struct Feed {
    watch: Option<Watch>,
    // A quick hide/reveal must not bypass the scan interval.
    next: Arc<Mutex<Instant>>,
    cache: Arc<Mutex<UsageCache<codex_usage::Usage>>>,
    pub(super) lines: Vec<String>,
    pub(super) codex: Option<codex_usage::Usage>,
}

impl Default for Feed {
    fn default() -> Self {
        Self {
            watch: None,
            next: Arc::new(Mutex::new(Instant::now())),
            cache: Arc::new(Mutex::new(UsageCache::new(Instant::now()))),
            lines: Vec::new(),
            codex: None,
        }
    }
}

impl Feed {
    pub(super) fn stop(&mut self) {
        self.watch = None;
    }

    fn start(&mut self, window: isize, codex_allowed: bool) {
        if self
            .watch
            .as_ref()
            .is_some_and(|watch| watch.codex_allowed == codex_allowed)
        {
            return;
        }
        self.stop();
        let (cancel, cancelled) = mpsc::channel();
        let (tx, updates) = mpsc::sync_channel(1);
        let next = Arc::clone(&self.next);
        let cache = Arc::clone(&self.cache);
        let spawned = thread::Builder::new()
            .name("menu-plugins".into())
            .spawn(move || {
                poll(
                    &next,
                    &cancelled,
                    tx,
                    INTERVAL,
                    || {
                        let enabled = codex_allowed
                            && enabled_marker(
                                &muelle_config::plugins::directory()
                                    .join(".catalog/codex-local.on"),
                            );
                        let usage = sample(&cache, enabled, Instant::now(), codex_usage::read);
                        (muelle_config::plugins::read(), usage)
                    },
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
                    codex_allowed,
                    updates,
                })
            }
            Err(error) => muelle_shell::log::line(&format!("menu bar plugins: {error}")),
        }
    }
}

fn poll<T: Clone + PartialEq>(
    next: &Mutex<Instant>,
    cancelled: &Receiver<()>,
    tx: SyncSender<T>,
    interval: Duration,
    mut read: impl FnMut() -> T,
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
        let codex = codex_allowed(self.widgets);
        if !codex {
            self.plugins.codex = None;
        }
        if self.widgets.plugins && (self.shown() || self.mirrors.iter().any(Self::shown)) {
            self.plugins.start(self.hwnd.0 as isize, codex);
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
        let Ok((lines, codex)) = watch.updates.try_recv() else {
            return Ok(());
        };
        self.plugins.lines = lines;
        self.plugins.codex = codex;
        let Some(mut look) = self.look.clone() else {
            return self.refresh(gfx);
        };
        look.plugins.clone_from(&self.plugins.lines);
        look.codex.clone_from(&self.plugins.codex);
        self.apply_look(gfx, look)
    }
}

#[cfg(test)]
mod tests;
