//! Settings exposes only two fixed actions. Neither takes a path or a command.

use muelle_config::plugins;

#[tauri::command]
pub async fn open_plugins() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let path = plugins::ensure_directory().map_err(|error| error.to_string())?;
        muelle_shell::launcher::open(&path.to_string_lossy()).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn add_clock_plugin() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(plugins::add_clock)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}
