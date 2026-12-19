//! Read-only Codex usage for the menu bar. Run on a background worker.
//! Only numeric counters leave the reader. Never log JSON or session paths.
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const DAY: u64 = 86400;
const TAIL_BYTES: usize = 192 * 1024;
const MAX_FILES: usize = 16;
const MAX_ENTRIES: usize = 512;
const MAX_LINE: usize = 8192;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Limit {
    used: u8,
    minutes: u64,
    reset: Option<u64>,
}

impl Limit {
    fn parse(value: &Value, now: u64) -> Option<Self> {
        let percent = value.get("used_percent")?.as_f64()?;
        if !(0.0..=100.0).contains(&percent) {
            return None;
        }
        let minutes = value.get("window_minutes")?.as_u64()?;
        if !(1..=90 * 1440).contains(&minutes) {
            return None;
        }
        let reset = match value.get("resets_at") {
            None | Some(Value::Null) => None,
            Some(r) => Some(
                r.as_u64()
                    .filter(|&t| t > now && t <= now + minutes * 60 + 300)?,
            ),
        };
        Some(Self {
            used: percent.round() as u8,
            minutes,
            reset,
        })
    }

    fn label(self, ru: bool, now: u64) -> String {
        let (days, hours, mins) = if ru {
            ("д", "ч", "мин")
        } else {
            ("d", "h", "min")
        };
        let window = if self.minutes.is_multiple_of(1440) {
            format!("{} {days}", self.minutes / 1440)
        } else if self.minutes.is_multiple_of(60) {
            format!("{} {hours}", self.minutes / 60)
        } else {
            format!("{} {mins}", self.minutes)
        };
        let used = if ru {
            "использовано"
        } else {
            "used"
        };
        let summary = format!("{window} · {used} {}%", self.used);
        let Some(reset) = self.reset else {
            return summary;
        };
        let remaining = reset.saturating_sub(now).div_ceil(60);
        let until = if ru {
            "сброс через"
        } else {
            "resets in"
        };
        let duration = if remaining >= 1440 {
            format!(
                "{} {days} {} {hours}",
                remaining / 1440,
                remaining % 1440 / 60
            )
        } else if remaining >= 60 {
            format!("{} {hours} {} {mins}", remaining / 60, remaining % 60)
        } else {
            format!("{remaining} {mins}")
        };
        format!("{summary} · {until} {duration}")
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Source {
    Limits(Limit, Option<Limit>),
    Session(u64),
}

/// Last observed rate limits, or the latest session's total token count when
/// the client does not report quotas. A session count is never a spend figure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Usage(Source);

impl Usage {
    pub fn percent(&self) -> Option<u8> {
        match self.0 {
            Source::Limits(first, _) => Some(first.used),
            Source::Session(_) => None,
        }
    }

    pub fn compact(&self) -> String {
        match self.0 {
            Source::Limits(first, _) => format!("Codex {}%", first.used),
            Source::Session(n) => format!("Codex {} tok", format_tokens(n)),
        }
    }

    pub fn tooltip(&self, ru: bool) -> String {
        self.describe(ru, now_secs().unwrap_or_default())
    }

    fn describe(&self, ru: bool, now: u64) -> String {
        match self.0 {
            Source::Limits(a, b) => {
                let first = a.label(ru, now);
                match b {
                    Some(b) => format!("Codex · {first}\n{}", b.label(ru, now)),
                    None => format!("Codex · {first}"),
                }
            }
            Source::Session(n) if ru => format!("Codex · последняя сессия · {n} токенов"),
            Source::Session(n) => format!("Codex · latest session · {n} tokens"),
        }
    }
}

fn format_tokens(n: u64) -> String {
    match n {
        0..1000 => n.to_string(),
        1000..1_000_000 => format!("{}k", n / 1000),
        1_000_000..1_000_000_000 => format!("{}.{:01}M", n / 1_000_000, n / 100_000 % 10),
        _ => format!("{}B", n / 1_000_000_000),
    }
}

#[derive(Default)]
struct Latest {
    quota: Option<(u64, Usage)>,
    tokens: Option<(u64, u64)>,
}

impl Latest {
    fn ingest(&mut self, line: &[u8], now: u64) {
        if line.len() > MAX_LINE || !line.windows(13).any(|s| s == br#""token_count""#) {
            return;
        }
        let Ok(raw) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let event = &raw["payload"];
        if raw["type"] != "event_msg" || event["type"] != "token_count" {
            return;
        }
        let Some(at) = raw["timestamp"].as_str().and_then(timestamp_ms) else {
            return;
        };
        if at / 1000 > now + 120 || now.saturating_sub(at / 1000) > DAY {
            return;
        }
        let limits = &event["rate_limits"];
        if !limits["limit_id"].is_null() && limits["limit_id"] != "codex" {
            return;
        }
        if let Some(total) = event["info"]["total_token_usage"]["total_tokens"].as_u64()
            && self.tokens.is_none_or(|(t, _)| at > t)
        {
            self.tokens = Some((at, total));
        }
        let mut valid = ["primary", "secondary"]
            .into_iter()
            .filter_map(|k| Limit::parse(&limits[k], now));
        if let Some(first) = valid.next()
            && self.quota.as_ref().is_none_or(|(t, _)| at > *t)
        {
            self.quota = Some((at, Usage(Source::Limits(first, valid.next()))));
        }
    }

    fn usage(self) -> Option<Usage> {
        self.quota
            .map(|(_, usage)| usage)
            .or_else(|| self.tokens.map(|(_, n)| Usage(Source::Session(n))))
    }
}

fn now_secs() -> Option<u64> {
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
}

fn timestamp_ms(s: &str) -> Option<u64> {
    let date = DateTime::parse_from_rfc3339(s).ok()?;
    if date.timestamp_subsec_nanos() >= 1_000_000_000 {
        return None;
    }
    date.timestamp_millis().try_into().ok()
}

pub(super) fn local_home(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        use windows::{Win32::Storage::FileSystem::GetDriveTypeW, core::PCWSTR};
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return false;
        };
        let Prefix::Disk(letter) = prefix.kind() else {
            return false;
        };
        // A mapped network volume may also look like a local drive letter.
        let root = [u16::from(letter), b':' as u16, b'\\' as u16, 0];
        const DRIVE_FIXED: u32 = 3;
        // SAFETY: root is a NUL-terminated drive root, live for this call.
        if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
            return false;
        }
    }
    path.is_absolute()
        && !path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
}

pub(super) fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reject junctions and all other reparse points, not just symlinks.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

pub(super) fn ordinary_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !linked(&m))
}

fn candidate(entry: fs::DirEntry) -> Option<(SystemTime, PathBuf)> {
    let name = entry.file_name();
    let name = name.to_str()?;
    if !name.starts_with("rollout-") || !name.ends_with(".jsonl") {
        return None;
    }
    let meta = entry.metadata().ok()?;
    if !meta.is_file() || linked(&meta) {
        return None;
    }
    Some((meta.modified().ok()?, entry.path()))
}

/// Fixed-depth, bounded scan. Windows may defer last-write metadata until the
/// writer closes, so rely on event timestamps, not the file age, for freshness.
fn candidates(home: &Path, now: u64) -> Option<Vec<(SystemTime, PathBuf)>> {
    if !local_home(home)
        || !home
            .ancestors()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .all(ordinary_dir)
    {
        return None;
    }
    let root = home.join("sessions");
    if !ordinary_dir(&root) {
        return None;
    }
    let mut files = Vec::new();
    let mut budget = MAX_ENTRIES;
    // Allow local date rollover plus conversations started in the past week.
    for offset in (-7..=1).rev() {
        let date = DateTime::<Utc>::from_timestamp(i64::try_from(now).ok()? + offset * 86400, 0)?;
        let day = root.join(date.format("%Y/%m/%d").to_string());
        if !day
            .ancestors()
            .take(3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .all(ordinary_dir)
        {
            continue;
        }
        let Ok(entries) = fs::read_dir(day) else {
            continue;
        };
        for entry in entries.take(budget) {
            budget -= 1;
            if let Some(file) = entry.ok().and_then(candidate) {
                files.push(file)
            }
        }
        if budget == 0 {
            break;
        }
    }
    files.sort_unstable_by_key(|(time, _)| std::cmp::Reverse(*time));
    files.truncate(MAX_FILES);
    Some(files)
}

fn tail(path: &Path, buf: &mut Vec<u8>) -> Option<()> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let mut file = options.open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || linked(&meta) {
        return None;
    }
    let start = meta.len().saturating_sub(TAIL_BYTES as u64);
    file.seek(SeekFrom::Start(start)).ok()?;
    buf.clear();
    file.take(TAIL_BYTES as u64).read_to_end(buf).ok()?;
    Some(())
}

fn read_home(home: &Path, now: u64) -> Option<Usage> {
    let mut latest = Latest::default();
    let mut buf = Vec::with_capacity(TAIL_BYTES + 1);
    for (_, path) in candidates(home, now)? {
        if tail(&path, &mut buf).is_none() {
            continue;
        }
        for line in buf.rsplit(|c| *c == b'\n') {
            latest.ingest(line, now);
        }
    }
    latest.usage()
}

pub fn read() -> Option<Usage> {
    let home = match env::var_os("CODEX_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env::var_os("USERPROFILE")?).join(".codex"),
    };
    read_home(&home, now_secs()?)
}

#[cfg(test)]
#[path = "codex_usage/tests.rs"]
mod tests;
