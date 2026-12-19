//! Built-ins are embedded at compile time. Third-party files stay owned by
//! their producers, so replacing a snapshot cannot undo a user's opt-out.

use super::{
    File, ITEM_LIMIT, Path, SystemTime, UNIX_EPOCH, Write, directory, fastllm, fs, io, is_link,
    local_directory, names, prepare, read_text, status, valid_name,
};
use serde::Serialize;

const CLOCKS: [(&str, &str, &str); 3] = [
    (
        "clock.json",
        "UTC",
        include_str!("../../../../scripts/plugins/clock.json"),
    ),
    (
        "moscow.json",
        "Moscow",
        r#"{"version":1,"label":"MSK","utcOffsetMinutes":180}"#,
    ),
    (
        "tokyo.json",
        "Tokyo",
        r#"{"version":1,"label":"Tokyo","utcOffsetMinutes":540}"#,
    ),
];
const FASTLLM: &str = "fastllm";
const MANIFEST: &str = include_str!("../../../../scripts/plugins/fastllm/fastllm.json");
const DISABLED: &str = "Muelle plugin disabled v1\n";

#[derive(Serialize)]
pub struct Catalog {
    pub enabled: bool,
    pub items: Vec<CatalogItem>,
}

#[derive(Serialize)]
pub struct CatalogItem {
    pub id: String,
    pub label: String,
    pub kind: &'static str,
    pub installed: bool,
    pub enabled: bool,
    pub status: &'static str,
    pub value: Option<String>,
}

fn refused() -> io::Error {
    io::Error::other("Unavailable plugin or unsafe plugin path")
}

fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        result => result.map(|_| true),
    }
}

/// Called only with the parent directory already guarded. A missing catalog is
/// the legacy setup, but an inaccessible one must never bypass the opt-outs.
fn state_guard(dir: &Path) -> io::Result<Option<Vec<File>>> {
    let path = dir.join(".catalog");
    if exists(&path)? {
        return local_directory(&path).map(Some).ok_or_else(refused);
    }
    Ok(None)
}

fn disabled(dir: &Path, id: &str) -> bool {
    exists(&dir.join(".catalog").join(format!("{id}.off"))).unwrap_or(true)
}

fn consented(dir: &Path) -> bool {
    read_text(&dir.join(".catalog/fastllm.json"))
        .is_some_and(|text| text.replace("\r\n", "\n") == MANIFEST.replace("\r\n", "\n"))
}

fn local_status(dir: &Path, id: &str, now: u64) -> Result<String, &'static str> {
    let text = read_text(&dir.join(id)).ok_or("invalid")?;
    status(&text, now)
}

/// The hot path only evaluates active sources up to the number of free slots.
pub(super) fn menu_items(dir: &Path, now: u64) -> io::Result<Vec<String>> {
    let state = state_guard(dir)?;
    let priority = (state.is_some() && !disabled(dir, FASTLLM) && consented(dir))
        .then(|| fastllm::read(now))
        .flatten();
    let local = names(dir)?
        .into_iter()
        .filter(|id| state.is_none() || !disabled(dir, id))
        .filter_map(|id| local_status(dir, &id, now).ok());
    Ok(priority.into_iter().chain(local).take(ITEM_LIMIT).collect())
}

fn item(id: &str, installed: bool, enabled: bool) -> CatalogItem {
    let (label, kind) = match CLOCKS.iter().find(|clock| clock.0 == id) {
        Some(clock) => (clock.1, "clock"),
        None if id == FASTLLM => ("FastLLM", "fastllm"),
        None => (id, "local"),
    };
    let status = if !installed {
        "available"
    } else if enabled {
        "paused"
    } else {
        "off"
    };
    CatalogItem {
        id: id.into(),
        label: label.into(),
        kind,
        installed,
        enabled,
        status,
        value: None,
    }
}

fn preview(dir: &Path, id: &str, now: u64) -> Result<String, &'static str> {
    if id != FASTLLM {
        return local_status(dir, id, now);
    }
    if !consented(dir) {
        return Err("invalid");
    }
    fastllm::status(now)
}

pub(super) fn list(dir: &Path, now: u64, enabled: bool) -> io::Result<Vec<CatalogItem>> {
    let Some(_guard) = local_directory(dir) else {
        if let Some(_parent) = dir.parent().and_then(local_directory)
            && exists(dir)?
        {
            return Err(refused());
        }
        return Ok(std::iter::once(item(FASTLLM, false, false))
            .chain(CLOCKS.iter().map(|clock| item(clock.0, false, false)))
            .collect());
    };
    let state = state_guard(dir)?;
    let native = state.is_some() && exists(&dir.join(".catalog/fastllm.json"))?;
    let mut items = vec![item(FASTLLM, native, native && !disabled(dir, FASTLLM))];
    for id in names(dir)? {
        items.push(item(&id, true, state.is_none() || !disabled(dir, &id)));
    }
    for (id, _, _) in CLOCKS {
        if !items.iter().any(|entry| entry.id == id) {
            items.push(item(id, false, false));
        }
    }
    if enabled {
        let mut slots = ITEM_LIMIT;
        for entry in items.iter_mut().filter(|entry| entry.enabled) {
            match preview(dir, &entry.id, now) {
                Ok(line) => {
                    entry.status = if slots == 0 { "overflow" } else { "ready" };
                    entry.value = Some(line);
                    slots = slots.saturating_sub(1);
                }
                Err(reason) => entry.status = reason,
            }
        }
    }
    Ok(items)
}

/// Inspecting the catalog never creates the plugin directory or consults a
/// disabled data source. The master preference is read by the native caller.
pub fn catalog(enabled: bool) -> io::Result<Catalog> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?;
    Ok(Catalog {
        enabled,
        items: list(&directory(), now.as_secs(), enabled)?,
    })
}

fn install(dir: &Path, id: &str, enable: bool) -> io::Result<()> {
    if id == FASTLLM {
        let path = dir.join(".catalog/fastllm.json");
        if enable && !exists(&path)? {
            return File::create_new(path)?.write_all(MANIFEST.as_bytes());
        }
        return if !enable || consented(dir) {
            Ok(())
        } else {
            Err(refused())
        };
    }
    let path = dir.join(id);
    if names(dir)?.iter().any(|name| name == id) {
        let meta = fs::symlink_metadata(path)?;
        return if meta.is_file() && !is_link(&meta) {
            Ok(())
        } else {
            Err(refused())
        };
    }
    let clock = CLOCKS
        .iter()
        .find(|clock| enable && clock.0 == id)
        .ok_or_else(refused)?;
    File::create_new(path)?.write_all(clock.2.as_bytes())
}

pub(super) fn change(dir: &Path, id: &str, enable: bool) -> io::Result<()> {
    if id != FASTLLM && !valid_name(id) {
        return Err(refused());
    }
    let _guard = prepare(dir)?;
    let state = dir.join(".catalog");
    let _state_guard = prepare(&state)?;
    install(dir, id, enable)?;
    let marker = state.join(format!("{id}.off"));
    match (enable, exists(&marker)?) {
        (false, false) => File::create_new(marker)?.write_all(DISABLED.as_bytes()),
        (true, true) if read_text(&marker).as_deref() == Some(DISABLED) => fs::remove_file(marker),
        (true, true) => Err(refused()),
        _ => Ok(()),
    }
}

pub fn set_enabled(id: &str, enabled: bool) -> io::Result<()> {
    change(&directory(), id, enabled)
}
