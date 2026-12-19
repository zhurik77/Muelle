//! Current-desktop switcher and local layouts. A layout can only operate on
//! still-open, tracked windows, never launch a program or close another window.
mod native;
mod storage;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

const MAX_LAYOUTS: usize = 16;
const MAX_WINDOWS: usize = 128;
type Outcome<T> = Result<T, &'static str>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    hwnd: isize,
    pid: u32,
    started: u64,
}

impl Target {
    // Never round a FILETIME through a JavaScript number.
    fn key(self) -> String {
        format!("{:x}-{:x}-{:x}", self.hwnd, self.pid, self.started)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Bounds {
    fn valid(self) -> bool {
        [self.left, self.top, self.right, self.bottom]
            .iter()
            .all(|v| (-131072..=131072).contains(v))
            && (1..=32768).contains(&(self.right - self.left))
            && (1..=32768).contains(&(self.bottom - self.top))
    }

    fn reachable(self, areas: &[Self]) -> Option<Self> {
        if !self.valid() {
            return None;
        }
        let width = self.right - self.left;
        let height = self.bottom - self.top;
        let accessible = areas.iter().any(|area| {
            self.right.min(area.right) - self.left.max(area.left) >= width.min(64)
                && self.top >= area.top - 24
                && self.top < area.bottom - 24
        });
        if accessible {
            return Some(self);
        }
        let primary = areas.first()?;
        let width = width.min(primary.right - primary.left);
        let height = height.min(primary.bottom - primary.top);
        let left = primary.left + (primary.right - primary.left - width) / 2;
        let top = primary.top + (primary.bottom - primary.top - height) / 2;
        Some(Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Placement {
    target: Target,
    rect: Bounds,
    maximized: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    name: String,
    windows: Vec<Placement>,
}

#[derive(Serialize)]
pub struct WindowInfo {
    key: String,
    app: String,
    title: String,
    minimized: bool,
    icon: Option<String>,
}

#[derive(Serialize)]
pub struct Summary {
    name: String,
    count: usize,
}

#[derive(Serialize)]
pub struct RestoreReport {
    total: usize,
    restored: usize,
}

fn clean_name(name: &str) -> Outcome<&str> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 40
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return Err("name");
    }
    Ok(name)
}

fn valid_layouts(layouts: &[Layout]) -> bool {
    let mut names = HashSet::new();
    layouts.len() <= MAX_LAYOUTS
        && layouts.iter().all(|layout| {
            let mut handles = HashSet::new();
            clean_name(&layout.name) == Ok(layout.name.as_str())
                && names.insert(layout.name.to_lowercase())
                && (1..=MAX_WINDOWS).contains(&layout.windows.len())
                && layout.windows.iter().all(|w| {
                    w.target.hwnd != 0
                        && w.target.pid != 0
                        && w.target.started != 0
                        && handles.insert(w.target.hwnd)
                        && w.rect.valid()
                })
        })
}

// Resolve keys against the current tracker snapshot, preserving native Z order.
fn select(available: &[Target], keys: &[String]) -> Outcome<Vec<Target>> {
    if keys.is_empty() {
        return Err("empty");
    }
    if keys.len() > MAX_WINDOWS || keys.iter().any(|key| key.len() > 42) {
        return Err("selection");
    }
    let chosen: HashSet<_> = keys.iter().map(String::as_str).collect();
    if chosen.len() != keys.len() {
        return Err("selection");
    }
    let matches: Vec<_> = available
        .iter()
        .copied()
        .filter(|target| chosen.contains(target.key().as_str()))
        .collect();
    if matches.len() != chosen.len() {
        return Err("stale");
    }
    Ok(matches)
}

async fn worker<T: Send + 'static>(
    task: impl FnOnce() -> Outcome<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _com = native::Apartment::new()?;
        task()
    })
    .await
    .map_err(|_| "worker".to_owned())?
    .map_err(str::to_owned)
}

#[tauri::command]
pub async fn list_windows() -> Result<Vec<WindowInfo>, String> {
    worker(|| Ok(native::windows())).await
}

#[tauri::command]
pub async fn switch_window(key: String) -> Result<(), String> {
    worker(move || native::activate(key)).await
}

#[tauri::command]
pub async fn list_spaces() -> Result<Vec<Summary>, String> {
    worker(|| storage::Store::local().summaries()).await
}

#[tauri::command]
pub async fn save_space(name: String, keys: Vec<String>) -> Result<Vec<Summary>, String> {
    worker(move || {
        let name = clean_name(&name)?.to_owned();
        let windows = native::capture(&keys)?;
        storage::Store::local().add(Layout { name, windows })
    })
    .await
}

#[tauri::command]
pub async fn restore_space(name: String) -> Result<RestoreReport, String> {
    worker(move || {
        let name = clean_name(&name)?;
        let layout = storage::Store::local()
            .read()?
            .into_iter()
            .find(|l| l.name == name)
            .ok_or("missing")?;
        Ok(native::restore(&layout.windows))
    })
    .await
}

#[tauri::command]
pub async fn remove_space(name: String) -> Result<Vec<Summary>, String> {
    worker(move || storage::Store::local().remove(clean_name(&name)?)).await
}
