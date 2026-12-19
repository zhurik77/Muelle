//! The panel shares Settings' single-instance process, never a polling daemon.
mod requests;
use muelle_shell::{launcher, monitor, status, system};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::POINT;

type Destination = (String, Option<(i32, i32)>);

#[derive(Default)]
pub struct Panel(Mutex<String>, requests::Requests<Destination>);

fn valid(page: &str) -> bool {
    matches!(
        page,
        "control"
            | "notifications"
            | "windows"
            | "spaces"
            | "plugins"
            | "settings"
            | "nook"
            | "nook-files"
            | "nook-media"
    )
}

pub fn route(app: &AppHandle, args: &[String]) -> bool {
    let Some(page) = args
        .iter()
        .find_map(|s| s.strip_prefix("--center="))
        .filter(|s| valid(s))
    else {
        return false;
    };
    if let Err(error) = show(app, page, super::navigation::display_point(args)) {
        muelle_shell::log::line(&format!("Ultimate: {error}"));
        return false;
    }
    true
}

#[tauri::command]
pub fn center_page(state: tauri::State<'_, Panel>) -> Result<String, String> {
    state
        .0
        .lock()
        .map(|value| value.clone())
        .map_err(|_| "Panel unavailable".to_owned())
}

#[tauri::command]
pub async fn open_center(app: AppHandle, page: String) -> Result<(), String> {
    if !valid(&page) {
        return Err("Unknown panel".into());
    }
    let point = app.cursor_position().ok().map(|p| (p.x as i32, p.y as i32));
    show(&app, &page, point)
}

fn show(app: &AppHandle, page: &str, point: Option<(i32, i32)>) -> Result<(), String> {
    app.state::<Panel>()
        .1
        .run((page.to_owned(), point), |(page, point)| {
            show_once(app, page, *point)
        })
}

fn show_once(app: &AppHandle, page: &str, point: Option<(i32, i32)>) -> Result<(), String> {
    if page == "settings" {
        super::show_window(app, point);
        return Ok(());
    }
    *app.state::<Panel>()
        .0
        .lock()
        .map_err(|_| "Panel unavailable")? = page.to_owned();
    let panel = if let Some(window) = app.get_webview_window("center") {
        window
            .emit("center-page", page)
            .map_err(|e| e.to_string())?;
        window
    } else {
        let mut config = app
            .config()
            .app
            .windows
            .first()
            .ok_or("Missing Settings")?
            .clone();
        config.label = "center".into();
        config.title = "DockTempo".into();
        config.center = false;
        let nook = matches!(page, "nook" | "nook-files" | "nook-media");
        config.width = if nook { 570. } else { 420. };
        config.height = if nook { 334. } else { 630. };
        config.focus = page != "nook-files";
        config.min_width = None;
        config.min_height = None;
        config.resizable = false;
        config.always_on_top = true;
        config.skip_taskbar = true;
        config.visible = false;
        WebviewWindowBuilder::from_config(app, &config)
            .and_then(|b| b.build())
            .map_err(|e| e.to_string())?
    };
    if let Some(screen) = point
        .and_then(|(x, y)| system::monitor_at(POINT { x, y }))
        .or_else(system::primary_monitor)
    {
        let (x, y, w, h) = if matches!(page, "nook" | "nook-files" | "nook-media") {
            nook_bounds(&screen)
        } else {
            bounds(&screen)
        };
        panel
            .set_position(tauri::PhysicalPosition::new(x, y))
            .map_err(|e| e.to_string())?;
        panel
            .set_size(tauri::PhysicalSize::new(w as u32, h as u32))
            .map_err(|e| e.to_string())?;
    }
    panel.show().map_err(|e| e.to_string())?;
    if page != "nook-files" {
        panel.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn nook_bounds(m: &system::Monitor) -> (i32, i32, i32, i32) {
    let px = |n: f32| (n * m.scale).round() as i32;
    let w = px(570.).min(m.work_right - m.work_left).max(1);
    let x = (m.screen.left + (m.screen.right - m.screen.left - w) / 2)
        .max(m.work_left)
        .min(m.work_right - w);
    let y = (m.screen.top + px(28.)).max(m.work_top);
    (x, y, w, px(334.).min(m.work_bottom - y).max(1))
}

fn bounds(m: &system::Monitor) -> (i32, i32, i32, i32) {
    let px = |n: f32| (n * m.scale).round() as i32;
    let gap = px(8.);
    let top = m.work_top.max(m.screen.top + px(26.)) + gap;
    let w = px(420.).min(m.work_right - m.work_left - 2 * gap).max(1);
    let h = px(630.).min(m.work_bottom - top - gap).max(1);
    (m.work_right - w - gap, top, w, h)
}

#[derive(serde::Serialize)]
pub struct Snapshot {
    cpu: Option<u8>,
    ram: Option<u8>,
    up: String,
    down: String,
    battery: Option<u8>,
    network: &'static str,
    plugins: Vec<String>,
}

fn read_snapshot() -> Result<Snapshot, String> {
    static SAMPLER: OnceLock<Mutex<monitor::Sampler>> = OnceLock::new();
    let reading = SAMPLER
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "Unavailable")?
        .sample();
    let rate = |value: Option<u64>| {
        value
            .map(|v| monitor::format_rate(v, false))
            .unwrap_or_else(|| "—".into())
    };
    let network = match status::network() {
        status::Network::Offline => "offline",
        status::Network::Airplane => "airplane",
        status::Network::Ethernet => "Ethernet",
        status::Network::Wifi {
            has_internet: true, ..
        } => "Wi-Fi",
        status::Network::Wifi { .. } => "local",
    };
    Ok(Snapshot {
        cpu: reading.cpu,
        ram: reading.memory,
        up: rate(reading.up),
        down: rate(reading.down),
        battery: system::battery().map(|b| b.percent),
        network,
        plugins: if super::get_config().menu_bar_plugins {
            muelle_config::plugins::read()
        } else {
            Vec::new()
        },
    })
}

#[tauri::command]
pub async fn center_snapshot() -> Result<Snapshot, String> {
    tauri::async_runtime::spawn_blocking(read_snapshot)
        .await
        .map_err(|_| "Sample failed")?
}

fn action(action: &str) -> Result<(), String> {
    match action {
        "notifications" => launcher::open_notifications(),
        "task-view" => launcher::open_task_view(),
        "quick" => launcher::open_quick_settings(),
        "network" => launcher::open_network_list(),
        "sound" => launcher::open_sound(),
        "power" => launcher::open_power_settings(),
        "bluetooth" => launcher::open_bluetooth(),
        "display" => return launcher::open("ms-settings:display").map_err(|e| e.to_string()),
        "focus" => return launcher::open("ms-settings:quiethours").map_err(|e| e.to_string()),
        _ => return Err("Unknown system action".into()),
    }
    Ok(())
}

#[tauri::command]
pub async fn center_action(action: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || self::action(&action))
        .await
        .map_err(|_| "Action failed")?
}

#[derive(serde::Serialize)]
pub struct Audio {
    percent: u8,
    muted: bool,
}

fn valid_audio(percent: Option<u8>, toggle: bool) -> bool {
    percent.is_none_or(|n| n <= 100) && !(toggle && percent.is_some())
}

// Synchronous Tauri commands run on the COM-initialized WebView UI thread.
// Follow the current output only for the duration of a read or a committed edit.
#[tauri::command]
pub fn center_audio(
    window: WebviewWindow,
    percent: Option<u8>,
    toggle: bool,
) -> Result<Audio, String> {
    if window.label() != "center" || !valid_audio(percent, toggle) {
        return Err("Invalid audio command".into());
    }
    let handle = window.hwnd().map_err(|e| e.to_string())?;
    let mut watch = status::AudioWatch::new(handle.0 as isize, 0).ok_or("No output device")?;
    if let Some(p) = percent {
        watch.set_percent(p).map_err(|e| e.to_string())?;
    } else if toggle {
        watch.toggle_mute().map_err(|e| e.to_string())?;
    }
    let volume = watch.volume().ok_or("No output device")?;
    Ok(Audio {
        percent: volume.percent,
        muted: volume.muted,
    })
}

#[cfg(test)]
mod tests;
