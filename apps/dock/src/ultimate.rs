//! Open the shared, on-demand desktop panel without blocking the dock thread.
use muelle_shell::{
    launcher, log,
    tracker::{self, TrackedWindow, WindowTracker},
};
use std::{
    cell::{Cell, RefCell},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Input::KeyboardAndMouse::{
            MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_OEM_3,
            VK_SPACE, VK_UP,
        },
        WindowsAndMessaging::GetCursorPos,
    },
};

const WINDOWS: usize = 0x4D55;
const CYCLE: usize = WINDOWS + 1;
const MISSION: usize = WINDOWS + 2;
thread_local! {
    static REGISTERED: Cell<[bool;3]> = const { Cell::new([false;3]) };
    static ORDER: RefCell<Cycle> = RefCell::default();
}

pub fn open(target: &'static str) {
    if target == "mission" {
        crate::mission::launch();
        return;
    }
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut point = POINT::default();
    // SAFETY: Coordinates are copied before dispatch, on the calling thread.
    let cursor = unsafe { GetCursorPos(&mut point) }.ok().map(|()| point);
    if let Err(error) = std::thread::Builder::new()
        .name("ultimate".into())
        .spawn(move || {
            let launched = std::env::current_exe().and_then(|path| {
                let mut command = Command::new(path.with_file_name("muelle-settings.exe"));
                command.arg(format!("--center={target}"));
                if let Some(p) = cursor {
                    command.arg(format!("--display-point={},{}", p.x, p.y));
                }
                command.spawn()
            });
            BUSY.store(false, Ordering::Release);
            if let Err(error) = launched {
                log::line(&format!("Ultimate: {error}"));
            }
        })
    {
        BUSY.store(false, Ordering::Release);
        log::line(&format!("Ultimate: {error}"));
    }
}

pub fn sync_shortcuts(hwnd: HWND, enabled: bool, mission: bool) {
    let keys = [
        (WINDOWS, MOD_CONTROL | MOD_ALT, VK_SPACE),
        (CYCLE, MOD_ALT, VK_OEM_3),
        (MISSION, MOD_CONTROL | MOD_ALT, VK_UP),
    ];
    let previous = REGISTERED.get();
    REGISTERED.set(std::array::from_fn(|i| {
        let enabled = enabled && (keys[i].0 != MISSION || mission);
        if enabled == previous[i] {
            return enabled;
        }
        let (id, mods, key) = keys[i];
        // SAFETY: Only our input window's owner thread changes its registrations.
        // DestroyWindow releases these keys even during an early shutdown.
        let result = unsafe {
            if enabled {
                RegisterHotKey(Some(hwnd), id as i32, mods | MOD_NOREPEAT, key.0.into())
            } else {
                UnregisterHotKey(Some(hwnd), id as i32)
            }
        };
        if let Err(error) = result {
            log::line(&format!("Ultimate shortcut {id}: {error}"));
            return previous[i];
        }
        enabled
    }));
}

pub fn owns(id: usize) -> bool {
    matches!(id, WINDOWS | CYCLE | MISSION)
}

pub fn hotkey(id: usize, tracker: &mut WindowTracker) {
    if id == MISSION {
        crate::mission::launch();
        return;
    }
    if id == WINDOWS {
        open("windows");
        return;
    }
    let foreground = tracker::foreground_window();
    let windows = tracker.list();
    if let Some(next) = ORDER.with_borrow_mut(|cycle| cycle.next(&windows, foreground)) {
        launcher::activate(&[next]);
    }
}

/// Activating an item changes Z-order. Retain the ring as long as the user
/// continues through it and all its handles still belong to this application.
#[derive(Default)]
struct Cycle {
    ring: Vec<isize>,
    last: Option<isize>,
}

impl Cycle {
    fn next(&mut self, windows: &[TrackedWindow], foreground: isize) -> Option<isize> {
        let app = &windows
            .iter()
            .find(|w| w.hwnd == foreground && !w.app_id.is_empty())?
            .app_id;
        let peers: Vec<_> = windows
            .iter()
            .filter(|w| &w.app_id == app)
            .map(|w| w.hwnd)
            .collect();
        if peers.len() < 2 {
            return None;
        }
        if self.last != Some(foreground)
            || self.ring.len() != peers.len()
            || !self.ring.iter().all(|hwnd| peers.contains(hwnd))
        {
            self.ring = peers;
        }
        let current = self.ring.iter().position(|&id| id == foreground)?;
        self.last = Some(self.ring[(current + 1) % self.ring.len()]);
        self.last
    }
}

#[cfg(test)]
mod tests;
