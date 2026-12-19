//! Local menu bar plugins. The only output is a short plain-text label. The
//! producer can be any program, but Muelle never starts it or follows a URL.

use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Deserializer};

mod catalog;
#[path = "../../../scripts/plugins/fastllm/plugin.rs"]
mod fastllm;
pub use catalog::{Catalog, CatalogItem, catalog, set_enabled};

const SCAN_LIMIT: usize = 64;
const ITEM_LIMIT: usize = 3;
const BYTE_LIMIT: u64 = 4096;

#[must_use]
pub fn directory() -> PathBuf {
    crate::default_path().with_file_name("plugins")
}

/// Only Settings creates this directory, in response to an explicit action.
fn prepare(path: &Path) -> io::Result<Vec<File>> {
    let refused = || io::Error::other("Expected a local plugin directory");
    let parent = path.parent().ok_or_else(refused)?;
    let _guard = local_directory(parent).ok_or_else(refused)?;
    if let Err(error) = fs::create_dir(path)
        && error.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(error);
    }
    local_directory(path).ok_or_else(refused)
}

pub fn ensure_directory() -> io::Result<PathBuf> {
    let dir = directory();
    let _guard = prepare(&dir)?;
    Ok(dir)
}

/// Returns false when a clock.json already exists, including a customized one.
pub fn add_clock() -> io::Result<bool> {
    install_clock(&directory())
}

fn install_clock(dir: &Path) -> io::Result<bool> {
    let _guard = prepare(dir)?;
    let mut file = match File::create_new(dir.join("clock.json")) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        result => result?,
    };
    file.write_all(include_bytes!("../../../scripts/plugins/clock.json"))?;
    Ok(true)
}

/// Read from a worker only while the user has plugins enabled. A missing
/// directory, invalid data or a file being replaced produces no item.
#[must_use]
pub fn read() -> Vec<String> {
    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return Vec::new();
    };
    read_from(&directory(), now.as_secs())
}

fn read_from(directory: &Path, now: u64) -> Vec<String> {
    let Some(_guard) = local_directory(directory) else {
        return Vec::new();
    };
    catalog::menu_items(directory, now).unwrap_or_default()
}

fn names(directory: &Path) -> io::Result<Vec<String>> {
    let mut names: Vec<_> = fs::read_dir(directory)?
        .take(SCAN_LIMIT)
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| valid_name(name))
        .collect();
    names.sort_unstable();
    Ok(names)
}

fn valid_name(name: &str) -> bool {
    let Some(id) = name.strip_suffix(".json") else {
        return false;
    };
    if !(1..=64).contains(&id.len())
        || !id.as_bytes()[0].is_ascii_alphanumeric()
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return false;
    }
    // Windows device names can refer to devices even with an extension.
    !matches!(
        id.to_ascii_uppercase().as_bytes(),
        b"CON"
            | b"PRN"
            | b"AUX"
            | b"NUL"
            | [b'C', b'O', b'M', b'0'..=b'9']
            | [b'L', b'P', b'T', b'0'..=b'9']
    )
}

#[cfg(windows)]
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;

#[cfg(windows)]
fn is_link(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link(meta: &Metadata) -> bool {
    meta.is_symlink()
}

#[cfg(windows)]
fn drive_type(root: [u16; 4]) -> u32 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    // SAFETY: local_drive supplies a NUL-terminated UTF-16 drive root and
    // the stack array remains valid for this synchronous Windows API call.
    unsafe { GetDriveTypeW(root.as_ptr()) }
}

/// A drive letter alone can be a mapped network share. Only known local
/// drive types qualify. Unknown, unavailable and remote drives fail closed.
#[cfg(windows)]
fn local_drive(path: &Path, query: impl FnOnce([u16; 4]) -> u32) -> bool {
    use std::path::{Component, Prefix};
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    const CDROM: u32 = 5;
    const RAMDISK: u32 = 6;
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return false;
    }
    let root = [letter, b':', b'\\', 0].map(u16::from);
    matches!(query(root), REMOVABLE | FIXED | CDROM | RAMDISK)
}

/// Reject UNC, mapped, device and relative paths. Open each component from the root
/// without following junctions. Keep handles without delete sharing until
/// the scan finishes so the directories cannot be swapped out mid-read.
#[cfg(windows)]
fn local_directory(path: &Path) -> Option<Vec<File>> {
    use std::os::windows::fs::OpenOptionsExt;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const SHARE_READ_WRITE: u32 = 3;
    if !local_drive(path, drive_type) {
        return None;
    }
    let parents: Vec<_> = path.ancestors().collect();
    parents
        .into_iter()
        .rev()
        .skip(1)
        .map(|part| {
            let handle = OpenOptions::new()
                .access_mode(0)
                .share_mode(SHARE_READ_WRITE)
                .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
                .open(part)
                .ok()?;
            let meta = handle.metadata().ok()?;
            (meta.is_dir() && !is_link(&meta)).then_some(handle)
        })
        .collect()
}

#[cfg(not(windows))]
fn local_directory(path: &Path) -> Option<Vec<File>> {
    let meta = fs::symlink_metadata(path).ok()?;
    (path.is_absolute() && meta.is_dir() && !is_link(&meta)).then(Vec::new)
}

fn read_text(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || is_link(&meta) || meta.len() > BYTE_LIMIT {
        return None;
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(OPEN_REPARSE_POINT);
    }
    let file = options.open(path).ok()?;
    let actual = file.metadata().ok()?;
    if !actual.is_file() || is_link(&actual) {
        return None;
    }
    let mut text = String::new();
    // The writer can extend the file after the first size check.
    let bytes = file.take(BYTE_LIMIT + 1).read_to_string(&mut text).ok()?;
    if bytes as u64 > BYTE_LIMIT {
        return None;
    }
    Some(text)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Plugin {
    version: u8,
    label: String,
    #[serde(default = "enabled")]
    enabled: bool,
    #[serde(default, deserialize_with = "present")]
    value: Option<String>,
    #[serde(default, deserialize_with = "present")]
    expires_at: Option<u64>,
    #[serde(default, deserialize_with = "present")]
    utc_offset_minutes: Option<i16>,
}

fn enabled() -> bool {
    true
}

/// Missing fields are optional, but an explicit null is not a valid value.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    input: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(input).map(Some)
}

#[cfg(test)]
fn parse(text: &str, now: u64) -> Option<String> {
    status(text, now).ok()
}

fn status(text: &str, now: u64) -> Result<String, &'static str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // Serde also accepts positional arrays for structs; require an object.
    if !text.trim_start().starts_with('{') {
        return Err("invalid");
    }
    let plugin: Plugin = serde_json::from_str(text).map_err(|_| "invalid")?;
    if plugin.version != 1 {
        return Err("invalid");
    }
    if !plugin.enabled {
        return Err("sourceOff");
    }
    let label = display_text(&plugin.label, 16).ok_or("invalid")?;
    match (plugin.value, plugin.expires_at, plugin.utc_offset_minutes) {
        (Some(value), expiry, None) => {
            let value = display_text(&value, 32).ok_or("invalid")?;
            if expiry.is_some_and(|end| now >= end) {
                return Err("expired");
            }
            Ok(format!("{label} {value}"))
        }
        (None, None, Some(offset @ -720..=840)) => {
            let minutes = ((now / 60 % 1440) as i32 + i32::from(offset)).rem_euclid(1440);
            Ok(format!("{label} {:02}:{:02}", minutes / 60, minutes % 60))
        }
        _ => Err("invalid"),
    }
}

fn display_text(text: &str, limit: usize) -> Option<&str> {
    let trimmed = text.trim();
    if trimmed.is_empty() || text.chars().count() > limit {
        return None;
    }
    // Reject line breaks, hidden delimiters and explicit direction controls
    // before trimming so a leading control never passes as whitespace.
    let hidden = text.chars().any(|c| {
        c.is_control()
            || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' |
            '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    });
    (!hidden).then_some(trimmed)
}

#[cfg(test)]
mod tests;
