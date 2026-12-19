//! Short-lived metadata for Mission Control. Keep the tracker's front-to-back
//! order and never write window captions or screenshots to disk.
use std::{collections::HashMap, path::Path};

use muelle_shell::{names, tracker};
use windows::{
    Win32::{
        Foundation::{FILETIME, HWND, RECT},
        System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        UI::WindowsAndMessaging::{
            GetWindowDisplayAffinity, GetWindowThreadProcessId, IsWindowVisible,
        },
    },
    core::Owned,
};

use super::desktops::Desktops;

#[derive(Clone)]
pub(super) struct Source {
    pub hwnd: isize,
    pub title: String,
    pub app: String,
    pub app_id: String,
    pub size: (i32, i32),
    pub minimized: bool,
    pub desktop: Option<usize>,
    pub protected: bool,
    owner: Owner,
}

impl Source {
    /// Recheck just before acting. A new process might have acquired both
    /// the old HWND and the old PID since the overview opened.
    pub fn is_current(&self) -> bool {
        self.owner.matches(Owner::query(self.hwnd))
    }

    /// An existing window can enable or disable capture protection without
    /// changing owner. Refresh both its DWM thumbnail and its caption.
    pub(super) fn needs_refresh(&self) -> bool {
        !self.is_current() || protection_changed(self.protected, display_affinity(self.hwnd))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Owner {
    pid: u32,
    thread: u32,
    started: u64,
}

impl Owner {
    fn query(raw: isize) -> Option<Self> {
        let hwnd = HWND(raw as *mut _);
        let mut pid = 0;
        // SAFETY: Read-only window and process queries. All outputs live for
        // the call, and Owned closes the process handle on every exit path.
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return None;
            }
            let thread = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if thread == 0 || pid == 0 || pid == std::process::id() {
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
                pid,
                thread,
                started,
            })
        }
    }

    fn matches(self, other: Option<Self>) -> bool {
        other == Some(self)
    }
}

fn dimensions(rect: RECT) -> Option<(i32, i32)> {
    let w = rect.right.checked_sub(rect.left)?;
    let h = rect.bottom.checked_sub(rect.top)?;
    (w > 0 && h > 0).then_some((w, h))
}

fn label(text: &str) -> String {
    text.chars()
        .filter(|ch| !matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .map(|ch| {
            if ch.is_control() || ch.is_whitespace() {
                ' '
            } else {
                ch
            }
        })
        .take(256)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn display_affinity(raw: isize) -> Option<u32> {
    let mut value = 0;
    // SAFETY: The affinity output is local and is read only after success.
    unsafe { GetWindowDisplayAffinity(HWND(raw as *mut _), &mut value) }
        .ok()
        .map(|()| value)
}

fn protected(affinity: Option<u32>) -> bool {
    // Non-layered windows need not expose an affinity. Use only DWM's own
    // previews in that case, never a capture fallback. Honor every nonzero
    // protection value, including any introduced by a future Windows build.
    affinity.is_some_and(|value| value != 0)
}

fn protection_changed(previous: bool, affinity: Option<u32>) -> bool {
    previous != protected(affinity)
}

fn caption(affinity: Option<u32>, read: impl FnOnce() -> String) -> (bool, String) {
    if protected(affinity) {
        return (true, String::new());
    }
    (false, label(&read()))
}

fn is_panel(app_id: &str, title: &str) -> bool {
    matches!(title, "Muelle Ultimate" | "DockTempo")
        && Path::new(app_id)
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("muelle-settings.exe"))
}

fn source(
    window: tracker::TrackedWindow,
    desktops: &Desktops,
    apps: &mut HashMap<String, String>,
) -> Option<Source> {
    let raw = window.hwnd;
    let hwnd = HWND(raw as *mut _);
    if tracker::is_desktop(hwnd) || tracker::is_switch_transient(hwnd) || tracker::is_launcher(hwnd)
    {
        return None;
    }
    let owner = Owner::query(raw)?;
    let (protected, title) = caption(display_affinity(raw), || tracker::title(raw));
    if is_panel(&window.app_id, &title) {
        return None;
    }
    let app = apps
        .entry(window.app_id.clone())
        .or_insert_with(|| label(&names::display_name(&window.app_id)))
        .clone();
    let size = tracker::visible_rect(raw)
        .and_then(dimensions)
        .or_else(|| tracker::normal_rect(raw).and_then(dimensions))
        .unwrap_or((16, 9));
    Some(Source {
        hwnd: raw,
        title,
        app,
        app_id: window.app_id,
        size,
        minimized: window.minimized,
        desktop: desktops.index_for(raw),
        protected,
        owner,
    })
}

/// Caller initializes COM for Shell app IDs, display names and desktop lookup.
pub(super) fn collect(desktops: &Desktops, own: isize) -> Vec<Source> {
    let mut apps = HashMap::new();
    tracker::WindowTracker::default()
        .list_with_workspaces(true)
        .into_iter()
        .filter(|window| window.hwnd != own)
        .filter_map(|window| source(window, desktops, &mut apps))
        .collect()
}

#[cfg(test)]
mod tests;

#[test]
fn refresh_on_protection_changes_in_both_directions() {
    for affinity in [None, Some(0)] {
        assert!(!protection_changed(false, affinity));
        assert!(protection_changed(true, affinity));
    }
    for affinity in [Some(1), Some(17), Some(0x40)] {
        assert!(protection_changed(false, affinity));
        assert!(!protection_changed(true, affinity));
    }
}
