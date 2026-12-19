//! Plugin actions accept catalog IDs only. Native code resolves every path.

use muelle_config::plugins;

fn catalog() -> Result<plugins::Catalog, String> {
    let enabled = muelle_config::load(&muelle_config::default_path())
        .map_err(|_| "Cannot read plugin preferences")?
        .is_some_and(|config| config.menu_bar_plugins);
    plugins::catalog(enabled).map_err(|_| "Cannot read plugins".to_owned())
}

#[tauri::command]
pub async fn plugin_catalog() -> Result<plugins::Catalog, String> {
    tauri::async_runtime::spawn_blocking(catalog)
        .await
        .map_err(|_| "Cannot load plugins")?
}

#[tauri::command]
pub async fn set_plugin_enabled(id: String, enabled: bool) -> Result<plugins::Catalog, String> {
    tauri::async_runtime::spawn_blocking(move || {
        plugins::set_enabled(&id, enabled).map_err(|_| "Cannot change this plugin")?;
        catalog()
    })
    .await
    .map_err(|_| "Cannot update plugins")?
}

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
