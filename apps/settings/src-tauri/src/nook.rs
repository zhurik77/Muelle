//! On-demand SMTC and a local-only file shelf. Commands are available only in
//! the center panel. File paths and media metadata never enter a log.
use std::{
    fs::{File, OpenOptions},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    sync::mpsc,
    time::Duration,
};

use tauri::WebviewWindow;
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::{
        Foundation::{ERROR_CANCELLED, GlobalFree, HANDLE, HGLOBAL, HWND},
        Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize,
            },
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::CF_HDROP,
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
        UI::Shell::{
            DROPFILES, FOS_ALLOWMULTISELECT, FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST,
            FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_NODEREFERENCELINKS, FileOpenDialog,
            IFileOpenDialog, SIGDN_FILESYSPATH,
        },
    },
    core::{HRESULT, PCWSTR, RuntimeType},
};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

type Outcome<T> = Result<T, &'static str>;
const LIMIT: usize = 32;

fn check_label(label: &str) -> Outcome<()> {
    (label == "center").then_some(()).ok_or("window")
}

async fn worker<T: Send + 'static>(
    work: impl FnOnce() -> Outcome<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| "worker")?
        .map_err(str::to_owned)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Read,
    PlayPause,
    Previous,
    Next,
}

impl Action {
    fn parse(name: &str) -> Outcome<Self> {
        match name {
            "read" => Ok(Self::Read),
            "play-pause" => Ok(Self::PlayPause),
            "previous" => Ok(Self::Previous),
            "next" => Ok(Self::Next),
            _ => Err("action"),
        }
    }

    fn apply(self, session: &Session) -> Outcome<()> {
        let operation = match self {
            Self::Read => return Ok(()),
            Self::Next => session.TrySkipNextAsync(),
            Self::Previous => session.TrySkipPreviousAsync(),
            Self::PlayPause => {
                let info = session.GetPlaybackInfo().map_err(|_| "media")?;
                if info
                    .Controls()
                    .and_then(|c| c.IsPlayPauseToggleEnabled())
                    .unwrap_or(false)
                {
                    session.TryTogglePlayPauseAsync()
                } else if matches!(
                    info.PlaybackStatus(),
                    Ok(Status::Playing | Status::Changing)
                ) {
                    session.TryPauseAsync()
                } else {
                    session.TryPlayAsync()
                }
            }
        };
        complete(operation, 1200)?
            .then_some(())
            .ok_or("unsupported")
    }
}

#[derive(serde::Serialize)]
pub struct Media {
    title: String,
    artist: String,
    playing: bool,
    cover: Option<String>,
}

// Keep WinRT objects on the apartment that created them. Only a wake-up
// crosses the callback boundary. A stalled player cannot block panel input.
fn complete<T: RuntimeType>(op: windows::core::Result<IAsyncOperation<T>>, ms: u64) -> Outcome<T> {
    let op = op.map_err(|_| "media")?;
    let (wake, ready) = mpsc::channel();
    op.SetCompleted(&AsyncOperationCompletedHandler::<T>::new(move |_, _| {
        let _ = wake.send(());
        Ok(())
    }))
    .map_err(|_| "media")?;
    if ready.recv_timeout(Duration::from_millis(ms)).is_err() {
        let _ = op.Cancel();
        return Err("timeout");
    }
    op.GetResults().map_err(|_| "media")
}

fn text(value: &str) -> String {
    value
        .chars()
        .filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .map(|c| {
            if c.is_control() || c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        .take(256)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn valid_size(bytes: u64) -> bool {
    (1..=512 * 1024).contains(&bytes)
}

fn artwork(thumbnail: IRandomAccessStreamReference) -> Option<String> {
    let stream = complete(thumbnail.OpenReadAsync(), 350).ok()?;
    let size = stream.Size().ok()?;
    if !valid_size(size) {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    if complete(reader.LoadAsync(size as u32), 350).ok()? != size as u32 {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    // Re-encode a bounded bitmap, never forward a player's URL or media type.
    let image = muelle_shell::imagery::decode(&bytes, 128, 16_000_000)?;
    super::data_uri(image)
}

fn media(action: Action) -> Outcome<Option<Media>> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: Each successful initialization is balanced on this worker.
            unsafe { RoUninitialize() };
        }
    }
    // SAFETY: All SMTC objects drop before their apartment.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| "worker")?;
    let _apartment = Apartment;
    let manager = complete(Manager::RequestAsync(), 1100)?;
    let Ok(session) = manager.GetCurrentSession() else {
        return Ok(None);
    };
    action.apply(&session)?;
    let props = complete(session.TryGetMediaPropertiesAsync(), 800)?;
    let playing = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .is_ok_and(|status| status == Status::Playing);
    Ok(Some(Media {
        title: text(&props.Title().unwrap_or_default().to_string_lossy()),
        artist: text(&props.Artist().unwrap_or_default().to_string_lossy()),
        playing,
        cover: props.Thumbnail().ok().and_then(artwork),
    }))
}

#[tauri::command]
pub async fn nook_media(window: WebviewWindow, action: String) -> Result<Option<Media>, String> {
    check_label(window.label())?;
    let action = Action::parse(&action)?;
    worker(move || media(action)).await
}

fn valid_component(part: &str) -> bool {
    if part.is_empty()
        || part.ends_with(['.', ' '])
        || part.contains(['/', ':', '*', '?', '"', '<', '>', '|'])
        || part.chars().any(char::is_control)
    {
        return false;
    }
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) {
        return false;
    }
    !stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|s| {
            matches!(
                s,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

fn path_shape(raw: &str) -> bool {
    matches!(raw.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z', b':', b'\\', ..])
        && raw.encode_utf16().take(32_767).count() < 32_767
        && raw[3..].split('\\').count() <= 256
        && raw[3..].split('\\').all(valid_component)
}

fn local_drive(kind: u32) -> bool {
    // Removable, fixed, optical or RAM disk. Drive letters can map to UNC.
    matches!(kind, 2 | 3 | 5 | 6)
}

fn guard_file(raw: &str) -> Outcome<Vec<File>> {
    if !path_shape(raw) {
        return Err("path");
    }
    let root = [raw.as_bytes()[0], b':', b'\\', 0].map(u16::from);
    // SAFETY: The root is a NUL-terminated drive letter path.
    if !local_drive(unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) }) {
        return Err("drive");
    }
    let path = Path::new(raw);
    // Walk from the root without following junctions or symlinks. Hold each
    // handle without delete sharing until the operation has been dispatched.
    path.ancestors()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .skip(1)
        .map(|part| {
            let handle = OpenOptions::new()
                .access_mode(0)
                .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
                .custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS).0)
                .open(part)
                .map_err(|_| "file")?;
            let meta = handle.metadata().map_err(|_| "file")?;
            let link = meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
            if link || (part == path && !meta.is_file()) || (part != path && !meta.is_dir()) {
                return Err("file");
            }
            Ok(handle)
        })
        .collect()
}

fn validate_selection(paths: Vec<String>) -> Outcome<Vec<String>> {
    if paths.len() > LIMIT {
        return Err("limit");
    }
    if paths.is_empty() {
        return Ok(paths);
    }
    let files: Vec<_> = paths
        .into_iter()
        .filter(|path| guard_file(path).is_ok())
        .collect();
    (!files.is_empty()).then_some(files).ok_or("file")
}

#[tauri::command]
pub async fn nook_validate(
    window: WebviewWindow,
    paths: Vec<String>,
) -> Result<Vec<String>, String> {
    check_label(window.label())?;
    worker(move || validate_selection(paths)).await
}

fn shell<T>(work: impl FnOnce() -> Outcome<T>) -> Outcome<T> {
    // SAFETY: This synchronous closure releases all COM objects before return.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|_| "worker")?;
    let result = work();
    // SAFETY: Balances the successful initialization on this worker thread.
    unsafe { CoUninitialize() };
    result
}

fn pick(owner: isize) -> Outcome<Vec<String>> {
    // SAFETY: Called on an initialized STA. The dialog owns its items, and
    // each returned file path is copied then freed even on conversion errors.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(|_| "dialog")?;
        let options = dialog.GetOptions().map_err(|_| "dialog")?
            | FOS_ALLOWMULTISELECT
            | FOS_FILEMUSTEXIST
            | FOS_FORCEFILESYSTEM
            | FOS_NODEREFERENCELINKS
            | FOS_NOCHANGEDIR
            | FOS_DONTADDTORECENT;
        dialog.SetOptions(options).map_err(|_| "dialog")?;
        if let Err(error) = dialog.Show(Some(HWND(owner as *mut _))) {
            if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(Vec::new());
            }
            return Err("dialog");
        }
        let items = dialog.GetResults().map_err(|_| "dialog")?;
        let count = items.GetCount().map_err(|_| "dialog")?;
        if count as usize > LIMIT {
            return Err("limit");
        }
        let mut paths = Vec::with_capacity(count as usize);
        for i in 0..count {
            let item = items.GetItemAt(i).map_err(|_| "dialog")?;
            let raw = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|_| "path")?;
            let path = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            paths.push(path.map_err(|_| "path")?);
        }
        validate_selection(paths)
    }
}

fn owner(window: &WebviewWindow) -> Outcome<isize> {
    check_label(window.label())?;
    window.hwnd().map(|h| h.0 as isize).map_err(|_| "window")
}

#[tauri::command]
pub async fn nook_pick(window: WebviewWindow) -> Result<Vec<String>, String> {
    let owner = owner(&window)?;
    worker(move || shell(|| pick(owner))).await
}

#[tauri::command]
pub async fn nook_reveal(window: WebviewWindow, path: String) -> Result<(), String> {
    check_label(window.label())?;
    worker(move || {
        shell(|| {
            let _guards = guard_file(&path)?;
            muelle_shell::launcher::reveal(&path).map_err(|_| "reveal")
        })
    })
    .await
}

fn drop_bytes(path: &str) -> Vec<u8> {
    let mut packet = vec![0; size_of::<DROPFILES>()];
    packet[..4].copy_from_slice(&(size_of::<DROPFILES>() as u32).to_le_bytes());
    let wide = std::mem::offset_of!(DROPFILES, fWide);
    packet[wide..wide + 4].copy_from_slice(&1u32.to_le_bytes());
    packet.extend(path.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes));
    packet
}

struct Block(HGLOBAL);

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: This guard owns the allocation up until SetClipboardData succeeds.
        unsafe {
            let _ = GlobalFree(Some(self.0));
        }
    }
}

fn copy_file(owner: isize, path: &str) -> Outcome<()> {
    let _guards = guard_file(path)?;
    let packet = drop_bytes(path);
    // Prepare everything before opening or clearing the user's clipboard.
    // SAFETY: The locked block has exactly packet.len() bytes, and on success
    // ownership transfers to Windows. CloseClipboard runs on every open path.
    unsafe {
        let memory = Block(GlobalAlloc(GMEM_MOVEABLE, packet.len()).map_err(|_| "memory")?);
        let dst = GlobalLock(memory.0);
        if dst.is_null() {
            return Err("memory");
        }
        std::ptr::copy_nonoverlapping(packet.as_ptr(), dst.cast(), packet.len());
        let _ = GlobalUnlock(memory.0);
        OpenClipboard(Some(HWND(owner as *mut _))).map_err(|_| "clipboard")?;
        let result = EmptyClipboard()
            .and_then(|()| SetClipboardData(CF_HDROP.0.into(), Some(HANDLE(memory.0.0))));
        if result.is_ok() {
            std::mem::forget(memory);
        }
        CloseClipboard().map_err(|_| "clipboard")?;
        result.map(|_| ()).map_err(|_| "clipboard")
    }
}

#[tauri::command]
pub async fn nook_copy(window: WebviewWindow, path: String) -> Result<(), String> {
    let owner = owner(&window)?;
    worker(move || copy_file(owner, &path)).await
}

#[cfg(test)]
mod tests;
