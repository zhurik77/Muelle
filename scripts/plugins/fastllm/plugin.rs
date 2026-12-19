//! Opt-in, local-only FastLLM provider. Never read a profile or contact the endpoint.

use serde::Deserialize;
use std::{
    env,
    fs::{self, OpenOptions},
    io::{ErrorKind, Read},
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

const MAX_SIZE: u64 = 65_536;
const MAX_AGE: u64 = 86_400;
const MAX_SSO: u64 = 366 * 86_400;
const MAX_LABEL: usize = 49;
type Status = Result<String, &'static str>;

pub(crate) fn read(now: u64) -> Option<String> {
    status(now).ok()
}

/// An explicit source is authoritative. A stale or broken snapshot must
/// never silently change the displayed metric to an unrelated total.
pub(crate) fn status(now: u64) -> Status {
    if let Some(path) = env::var_os("FASTLLM_CDEK_CONFIG") {
        return sources(Path::new(&path), None, now);
    }
    let appdata = env::var_os("APPDATA").ok_or("missing")?;
    let primary = Path::new(&appdata).join("FastLLM_CDEK/usage.json");
    let fallback = env::var_os("MUELLE_FASTLLM_STATS").map(PathBuf::from);
    match sources(&primary, fallback.as_deref(), now) {
        Err("missing") if fallback.is_none() => private_stats(&super::directory(), now),
        result => result,
    }
}

fn sources(primary: &Path, fallback: Option<&Path>, now: u64) -> Status {
    match snapshot(primary, "usage.json", now) {
        Err("missing") => stats(&snapshot(fallback.ok_or("missing")?, "stats.json", now)?),
        Ok(text) => usage(&text, now),
        Err(reason) => Err(reason),
    }
}

fn private_stats(dir: &Path, now: u64) -> Status {
    let catalog = dir.join(".catalog");
    let _guard = super::local_directory(&catalog).ok_or("missing")?;
    let text = super::read_text(&catalog.join("fastllm-stats-path.txt")).ok_or("missing")?;
    let path = text.trim_start_matches('\u{feff}').trim();
    if path.chars().any(char::is_control) {
        return Err("invalid");
    }
    stats(&snapshot(Path::new(path), "stats.json", now)?)
}

fn validate_path(path: &Path, name: &str) -> Result<(), &'static str> {
    if !path.is_absolute()
        || path.file_name().is_none_or(|file| file != name)
        || path.components().any(|c| c == Component::ParentDir)
    {
        return Err("invalid");
    }
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)))
    {
        return Err("invalid");
    }
    Ok(())
}

fn snapshot(path: &Path, name: &str, now: u64) -> Status {
    validate_path(path, name)?;
    let _guard = super::local_directory(path.parent().ok_or("invalid")?).ok_or("missing")?;
    let meta = fs::symlink_metadata(path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => "missing",
        _ => "invalid",
    })?;
    if !meta.is_file() || super::is_link(&meta) || meta.len() > MAX_SIZE {
        return Err("invalid");
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(super::OPEN_REPARSE_POINT);
    }
    let file = options.open(path).map_err(|_| "invalid")?;
    let actual = file.metadata().map_err(|_| "invalid")?;
    if !actual.is_file() || super::is_link(&actual) || actual.len() > MAX_SIZE {
        return Err("invalid");
    }
    let modified = actual
        .modified()
        .map_err(|_| "invalid")?
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "invalid")?
        .as_secs();
    if modified > now.saturating_add(60) {
        return Err("invalid");
    }
    if now.saturating_sub(modified) > MAX_AGE {
        return Err("stale");
    }
    let mut text = String::new();
    file.take(MAX_SIZE + 1)
        .read_to_string(&mut text)
        .map_err(|_| "invalid")?;
    if text.len() as u64 > MAX_SIZE {
        return Err("invalid");
    }
    Ok(text)
}

#[derive(Deserialize)]
struct Usage {
    endpoint: Option<String>,
    tokens_used: Option<u64>,
    tokens_limit: Option<u64>,
    sso_token_expiry_ms: Option<u64>,
}

#[derive(Deserialize)]
struct Stats {
    total_tokens: u64,
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, &'static str> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if !text.starts_with('{') {
        return Err("invalid");
    }
    serde_json::from_str(text).map_err(|_| "invalid")
}

fn stats(text: &str) -> Status {
    let data: Stats = decode(text)?;
    Ok(format!("FastLLM {} tok", count(data.total_tokens)?))
}

fn usage(text: &str, now: u64) -> Status {
    let data: Usage = decode(text)?;
    let server = data
        .endpoint
        .as_deref()
        .map(|s| host(s).ok_or("invalid"))
        .transpose()?;
    let tokens = match (data.tokens_used, data.tokens_limit) {
        (None, None) => String::new(),
        (None, Some(_)) | (_, Some(0)) => return Err("invalid"),
        (Some(used), None) => format!(" {} tok", count(used)?),
        (Some(used), Some(limit)) => format!(" {}/{}", count(used)?, count(limit)?),
    };
    let sso = match data.sso_token_expiry_ms {
        Some(expiry) => format!(" SSO {}", remaining(expiry, now)?),
        None => String::new(),
    };
    let server =
        server.filter(|s| "FastLLM ".len() + s.len() + tokens.len() + sso.len() <= MAX_LABEL);
    if tokens.is_empty() && sso.is_empty() && server.is_none() {
        return Err("invalid");
    }
    let server = server.map(|name| format!(" {name}")).unwrap_or_default();
    Ok(format!("FastLLM{server}{tokens}{sso}"))
}

fn count(value: u64) -> Status {
    let (unit, suffix) = match value {
        0..=999 => return Ok(value.to_string()),
        1_000..=999_999 => (1_000, "k"),
        1_000_000..=999_999_999 => (1_000_000, "M"),
        1_000_000_000..=999_999_999_999 => (1_000_000_000, "B"),
        _ => return Err("invalid"),
    };
    let whole = value / unit;
    let digit = value % unit / (unit / 10);
    if digit == 0 || whole >= 100 {
        Ok(format!("{whole}{suffix}"))
    } else {
        Ok(format!("{whole}.{digit}{suffix}"))
    }
}

fn remaining(expiry_ms: u64, now: u64) -> Status {
    match expiry_ms.div_ceil(1000).saturating_sub(now) {
        0 => Err("expired"),
        1..=59 => Ok("<1m".into()),
        s @ 60..=3599 => Ok(format!("{}m", s / 60)),
        s @ 3600..=86399 => Ok(format!("{}h{:02}m", s / 3600, s / 60 % 60)),
        s @ 86400..=MAX_SSO => Ok(format!("{}d", s / 86400)),
        _ => Err("invalid"),
    }
}

fn host(endpoint: &str) -> Option<&str> {
    let url = endpoint
        .strip_prefix("https://")
        .or_else(|| endpoint.strip_prefix("http://"))?;
    let authority = url.split(['/', '?', '#']).next()?;
    let name = match authority.split_once(':') {
        Some((name, port)) if port.parse::<u16>().is_ok_and(|n| n > 0) => name,
        Some(_) => return None,
        None => authority,
    };
    if name.parse::<std::net::Ipv4Addr>().is_ok() {
        return Some(name);
    }
    let valid = name.len() <= 253
        && (name == "localhost" || name.contains('.'))
        && name.bytes().any(|c| c.is_ascii_alphabetic())
        && name.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        });
    valid.then_some(name)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
