use std::{io, process::Command};

/// Never derive an executable or argument from WebView data or the search path.
fn mission_command() -> io::Result<Command> {
    let mut command = Command::new(super::dock_exe()?);
    command.arg("--mission-control");
    Ok(command)
}

#[tauri::command]
pub async fn open_mission_control() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        mission_command()?.spawn()?;
        Ok::<(), io::Error>(())
    })
    .await
    .map_err(|_| "mission".to_owned())?
    .map_err(|error| {
        muelle_shell::log::line(&format!("Mission Control: {error}"));
        "mission".to_owned()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn launches_only_the_sibling_dock_and_mission_flag() -> std::io::Result<()> {
        let command = super::mission_command()?;
        let path = std::env::current_exe()?.with_file_name("muelle.exe");
        assert_eq!(command.get_program(), path.as_os_str());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [std::ffi::OsStr::new("--mission-control")]
        );
        Ok(())
    }
}
