use std::collections::{HashMap, HashSet};

use muelle_shell::{icons, launcher, names, system, tracker};
use windows::{
    Win32::{
        Foundation::{FILETIME, HWND, RECT, RPC_E_CHANGED_MODE},
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::WindowsAndMessaging::{
            GetWindowPlacement, GetWindowThreadProcessId, IsWindow, SW_SHOWMAXIMIZED,
            SW_SHOWNOACTIVATE, SetWindowPlacement, WINDOWPLACEMENT, WPF_ASYNCWINDOWPLACEMENT,
        },
    },
    core::Owned,
};

use super::{Bounds, Outcome, Placement, RestoreReport, Target, WindowInfo, select};

pub(super) struct Apartment(bool);

impl Apartment {
    pub(super) fn new() -> Outcome<Self> {
        // SAFETY: Each successful initialization is balanced on this worker.
        let status = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if status.is_err() && status != RPC_E_CHANGED_MODE {
            return Err("worker");
        }
        Ok(Self(status.is_ok()))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Runs on the same thread as the matching CoInitializeEx.
            unsafe { CoUninitialize() };
        }
    }
}

impl Target {
    fn query(raw: isize) -> Option<Self> {
        let hwnd = HWND(raw as *mut _);
        let mut pid = 0;
        // SAFETY: Window handles are queried only, outputs remain in scope,
        // and Owned closes the process handle after reading creation time.
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool()
                || GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0
                || pid == 0
                || pid == std::process::id()
            {
                return None;
            }
            let process =
                Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
            let mut start = FILETIME::default();
            let mut end = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            GetProcessTimes(*process, &mut start, &mut end, &mut kernel, &mut user).ok()?;
            let started = (u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime);
            Some(Self {
                hwnd: raw,
                pid,
                started,
            })
        }
    }

    fn current(self) -> Option<HWND> {
        (Self::query(self.hwnd) == Some(self)).then_some(HWND(self.hwnd as *mut _))
    }
}

fn tracked() -> impl Iterator<Item = (Target, tracker::TrackedWindow)> {
    tracker::WindowTracker::default()
        .list()
        .into_iter()
        .filter_map(|window| Some((Target::query(window.hwnd)?, window)))
}

pub(super) fn windows() -> Vec<WindowInfo> {
    let mut apps = HashMap::new();
    tracked()
        .map(|(target, window)| {
            let (app, icon) = apps.entry(window.app_id.clone()).or_insert_with(|| {
                let name = names::display_name(&window.app_id);
                let image = icons::load_icon(&window.app_id, 32)
                    .ok()
                    .and_then(crate::data_uri);
                (name, image)
            });
            WindowInfo {
                key: target.key(),
                app: app.clone(),
                title: tracker::title(target.hwnd),
                minimized: window.minimized,
                icon: icon.clone(),
            }
        })
        .collect()
}

pub(super) fn activate(key: String) -> Outcome<()> {
    let live: Vec<_> = tracked().map(|(target, _)| target).collect();
    let targets = select(&live, &[key])?;
    let target = targets.first().ok_or("stale")?;
    target.current().ok_or("stale")?;
    launcher::activate(&[target.hwnd]);
    Ok(())
}

pub(super) fn capture(keys: &[String]) -> Outcome<Vec<Placement>> {
    let live: Vec<_> = tracked()
        .filter(|(_, w)| !w.minimized)
        .map(|(target, _)| target)
        .collect();
    let targets = select(&live, keys)?;
    let monitors = system::monitors();
    targets
        .into_iter()
        .map(|target| {
            let hwnd = target.current().ok_or("stale")?;
            let (screen, maximized) = tracker::screen_rect(target.hwnd).ok_or("stale")?;
            let rect = if maximized {
                Bounds::from_rect(placement(hwnd).ok_or("stale")?.rcNormalPosition)
            } else {
                // For a snapped window rcNormalPosition describes its old, unsnapped
                // size. Convert the actual screen rectangle to workspace coordinates.
                workspace_bounds(screen, &monitors)
            };
            if !rect.valid() {
                return Err("stale");
            }
            Ok(Placement {
                target,
                rect,
                maximized,
            })
        })
        .collect()
}

impl Bounds {
    fn from_rect(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

fn workspace_bounds(screen: RECT, monitors: &[system::Monitor]) -> Bounds {
    let best = monitors.iter().max_by_key(|m| {
        let width = screen
            .right
            .min(m.screen.right)
            .saturating_sub(screen.left.max(m.screen.left));
        let height = screen
            .bottom
            .min(m.screen.bottom)
            .saturating_sub(screen.top.max(m.screen.top));
        i64::from(width.max(0)) * i64::from(height.max(0))
    });
    let Some(monitor) = best else {
        return Bounds::from_rect(screen);
    };
    let dx = monitor.work_left - monitor.screen.left;
    let dy = monitor.work_top - monitor.screen.top;
    Bounds {
        left: screen.left.saturating_sub(dx),
        top: screen.top.saturating_sub(dy),
        right: screen.right.saturating_sub(dx),
        bottom: screen.bottom.saturating_sub(dy),
    }
}

fn placement(hwnd: HWND) -> Option<WINDOWPLACEMENT> {
    let mut record = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: The record is allocated and initialized for this call.
    unsafe { GetWindowPlacement(hwnd, &mut record).ok()? };
    Some(record)
}

pub(super) fn restore(windows: &[Placement]) -> RestoreReport {
    let live: HashSet<_> = tracked().map(|(target, _)| target).collect();
    let areas: Vec<_> = system::monitors()
        .into_iter()
        .map(|m| Bounds {
            left: m.screen.left,
            top: m.screen.top,
            right: m.screen.left + (m.work_right - m.work_left),
            bottom: m.screen.top + (m.work_bottom - m.work_top),
        })
        .collect();
    let restored = windows
        .iter()
        .rev()
        .filter(|window| live.contains(&window.target))
        .filter_map(|window| apply(window, &areas))
        .count();
    RestoreReport {
        total: windows.len(),
        restored,
    }
}

fn apply(window: &Placement, areas: &[Bounds]) -> Option<()> {
    let Bounds {
        left,
        top,
        right,
        bottom,
    } = window.rect.reachable(areas)?;
    let current = placement(window.target.current()?)?;
    let state = if window.maximized {
        SW_SHOWMAXIMIZED
    } else {
        SW_SHOWNOACTIVATE
    };
    let next = WINDOWPLACEMENT {
        rcNormalPosition: RECT {
            left,
            top,
            right,
            bottom,
        },
        flags: WPF_ASYNCWINDOWPLACEMENT,
        showCmd: state.0 as u32,
        ..current
    };
    let hwnd = window.target.current()?;
    // SAFETY: Re-checked against the saved PID and process creation time.
    // The OS copies the placement if it queues the operation to another thread.
    unsafe { SetWindowPlacement(hwnd, &next).ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapped_position_uses_the_work_offset_of_the_display_with_most_overlap() {
        let screen = RECT {
            left: -1250,
            top: 40,
            right: 120,
            bottom: 740,
        };
        let primary = system::Monitor {
            screen: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            work_left: 0,
            work_top: 24,
            work_right: 1920,
            work_bottom: 1080,
            scale: 1.0,
        };
        let secondary = system::Monitor {
            screen: RECT {
                left: -1280,
                top: 0,
                right: 0,
                bottom: 800,
            },
            work_left: -1250,
            work_top: 40,
            work_right: 0,
            work_bottom: 800,
            scale: 1.25,
        };
        let rect = workspace_bounds(screen, &[primary, secondary]);
        assert_eq!(
            rect,
            Bounds {
                left: -1280,
                top: 0,
                right: 90,
                bottom: 700
            }
        );
        assert_eq!(workspace_bounds(screen, &[]), Bounds::from_rect(screen));
    }

    #[test]
    fn invalid_handles_cannot_be_restored() {
        let target = Target {
            hwnd: 0,
            pid: 1,
            started: 1,
        };
        let rect = Bounds {
            left: 0,
            top: 0,
            right: 800,
            bottom: 600,
        };
        let window = Placement {
            target,
            rect,
            maximized: true,
        };
        assert!(target.current().is_none());
        assert!(apply(&window, &[rect]).is_none());
    }
}
