//! Windows exposes window membership through IVirtualDesktopManager, but
//! no public method for enumerating or switching desktops. Use Explorer's
//! read-only ordering only when consistent, and verify each shell shortcut.
use std::{
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HWND},
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Registry::{
                HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
                RegGetValueW,
            },
            RemoteDesktop::ProcessIdToSessionId,
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
                KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_D,
                VK_LCONTROL, VK_LEFT, VK_LWIN, VK_MENU, VK_RIGHT, VK_RWIN, VK_SHIFT,
            },
            Shell::{IVirtualDesktopManager, VirtualDesktopManager},
        },
    },
    core::{GUID, HSTRING, PCWSTR, w},
};

const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
const ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
const MAX_DESKTOPS: usize = 128;
const CHANGED: &str = "The desktop list changed or is unavailable";
const TIMEOUT: &str = "Explorer did not confirm the desktop change";

pub(super) struct Desktop {
    /// Empty for a default desktop. The view supplies the localized ordinal.
    pub name: String,
}

pub(super) struct Desktops {
    pub items: Vec<Desktop>,
    pub current: usize,
    state: Option<State>,
    manager: Option<IVirtualDesktopManager>,
}

#[derive(Debug, PartialEq, Eq)]
struct State {
    ids: Vec<GUID>,
    current: usize,
}

impl Desktops {
    /// Construct and use the shell interface on the same COM-initialized thread.
    pub fn read() -> Self {
        let state = State::read();
        let items = match &state {
            Some(data) => data
                .ids
                .iter()
                .map(|id| Desktop {
                    name: desktop_name(id),
                })
                .collect(),
            None => vec![Desktop {
                name: String::new(),
            }],
        };
        // SAFETY: In-process COM pointer returned with an owned reference.
        let manager = unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }.ok();
        Self {
            items,
            current: state.as_ref().map_or(0, |s| s.current),
            state,
            manager,
        }
    }

    pub fn can_switch(&self) -> bool {
        self.state.is_some()
    }

    pub fn index_for(&self, hwnd: isize) -> Option<usize> {
        let manager = self.manager.as_ref()?;
        let state = self.state.as_ref()?;
        let hwnd = HWND(hwnd as *mut _);
        if hwnd.is_invalid() {
            return None;
        }
        // SAFETY: Read-only shell queries, both check for stale window handles.
        unsafe {
            let id = manager.GetWindowDesktopId(hwnd).ok();
            let index = id.and_then(|id| state.ids.iter().position(|&item| item == id));
            // Pinned windows can have a special ID or the ID of their home desktop.
            if index != Some(self.current)
                && manager
                    .IsWindowOnCurrentVirtualDesktop(hwnd)
                    .is_ok_and(|yes| yes.as_bool())
            {
                return Some(self.current);
            }
            index
        }
    }

    /// May block briefly. Do this after dismissing the overlay, away from the dock loop.
    pub fn switch_to(&self, index: usize) -> Result<(), String> {
        let Some(initial) = &self.state else {
            return if index == 0 {
                Ok(())
            } else {
                Err(CHANGED.into())
            };
        };
        if index >= initial.ids.len() {
            return Err(CHANGED.into());
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut current = initial.current;
        while current != index {
            let (key, next) = initial.step(current, index).ok_or(CHANGED)?;
            let is_current = |s: &State| initial.position(s) == Some(current);
            press(key, deadline, is_current)?;
            confirm(deadline, |s| initial.position(s) == Some(next))?;
            current = next;
        }
        let live = State::read().ok_or(CHANGED)?;
        if initial.position(&live) != Some(index) {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    /// Only the explicit + button requests a new desktop. Never close desktops.
    pub fn create(&self) -> Result<(), String> {
        let initial = self
            .state
            .as_ref()
            .filter(|s| s.ids.len() < MAX_DESKTOPS)
            .ok_or(CHANGED)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        press(VK_D, deadline, |s| initial == s)?;
        confirm(deadline, |s| initial.created(s))
    }
}

impl State {
    fn read() -> Option<Self> {
        let ids = value(
            ROOT,
            w!("VirtualDesktopIDs"),
            RRF_RT_REG_BINARY,
            MAX_DESKTOPS as u32 * 16,
        )
        .ok()??;
        let global = || value(ROOT, w!("CurrentVirtualDesktop"), RRF_RT_REG_BINARY, 16);
        let session = || {
            let mut id = 0;
            // SAFETY: The second argument is a writable session identifier.
            unsafe { ProcessIdToSessionId(std::process::id(), &mut id) }.map_err(|_| ())?;
            let path = format!(r"{EXPLORER}\SessionInfo\{id}\VirtualDesktops");
            value(&path, w!("CurrentVirtualDesktop"), RRF_RT_REG_BINARY, 16)
        };
        let current = if muelle_shell::system::is_windows_11() {
            match global().ok()? {
                None => session().ok()?,
                some => some,
            }
        } else {
            match session().ok()? {
                None => global().ok()?,
                some => some,
            }
        };
        Self::parse(&ids, current.as_deref())
    }

    fn parse(raw: &[u8], current: Option<&[u8]>) -> Option<Self> {
        if raw.is_empty() || !raw.len().is_multiple_of(16) || raw.len() > 16 * MAX_DESKTOPS {
            return None;
        }
        let ids = raw.chunks_exact(16).map(guid).collect::<Option<Vec<_>>>()?;
        if ids
            .iter()
            .enumerate()
            .any(|(i, id)| *id == GUID::zeroed() || ids[..i].contains(id))
        {
            return None;
        }
        let current = match current {
            None if ids.len() == 1 => 0,
            raw => {
                let id = guid(raw?)?;
                ids.iter().position(|&item| item == id)?
            }
        };
        Some(Self { ids, current })
    }

    fn position(&self, other: &Self) -> Option<usize> {
        (self.ids == other.ids).then_some(other.current)
    }

    fn step(&self, current: usize, target: usize) -> Option<(VIRTUAL_KEY, usize)> {
        if current.max(target) >= self.ids.len() || current == target {
            None
        } else if current < target {
            Some((VK_RIGHT, current + 1))
        } else {
            Some((VK_LEFT, current - 1))
        }
    }

    fn created(&self, next: &Self) -> bool {
        next.ids.len() == self.ids.len() + 1
            && !self.ids.contains(&next.ids[next.current])
            && self.ids.iter().all(|id| next.ids.contains(id))
    }
}

fn guid(bytes: &[u8]) -> Option<GUID> {
    let b: &[u8; 16] = bytes.try_into().ok()?;
    Some(GUID::from_values(
        u32::from_le_bytes(b[0..4].try_into().ok()?),
        u16::from_le_bytes(b[4..6].try_into().ok()?),
        u16::from_le_bytes(b[6..8].try_into().ok()?),
        b[8..].try_into().ok()?,
    ))
}

fn value(
    path: &str,
    name: PCWSTR,
    kind: REG_ROUTINE_FLAGS,
    limit: u32,
) -> Result<Option<Vec<u8>>, ()> {
    let path = HSTRING::from(path);
    let mut buffer = vec![0u8; limit as usize];
    let mut bytes = limit;
    // SAFETY: RegGetValueW accepts a byte buffer, capped by the given byte count.
    // The subkey and the static value name are NUL-terminated.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &path,
            name,
            kind,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    status.ok().map_err(|_| ())?;
    buffer.truncate(bytes as usize);
    Ok(Some(buffer))
}

fn desktop_name(id: &GUID) -> String {
    let path = format!(r"{ROOT}\Desktops\{{{id:?}}}");
    let Ok(Some(bytes)) = value(&path, w!("Name"), RRF_RT_REG_SZ, 1024) else {
        return String::new();
    };
    let text: Vec<_> = bytes
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    name_text(&text)
}

fn name_text(text: &[u16]) -> String {
    let end = text.iter().position(|&n| n == 0).unwrap_or(text.len());
    String::from_utf16(&text[..end])
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(80)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn chord(key: VIRTUAL_KEY) -> [INPUT; 6] {
    let keys = [VK_LCONTROL, VK_LWIN, key];
    std::array::from_fn(|i| {
        let vk = keys[if i < 3 { i } else { 5 - i }];
        let flags = if matches!(vk, VK_LWIN | VK_LEFT | VK_RIGHT) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            KEYBD_EVENT_FLAGS(0)
        };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: if i < 3 {
                        flags
                    } else {
                        flags | KEYEVENTF_KEYUP
                    },
                    ..Default::default()
                },
            },
        }
    })
}

fn press(
    key: VIRTUAL_KEY,
    deadline: Instant,
    valid: impl FnOnce(&State) -> bool,
) -> Result<(), String> {
    let keys = [VK_MENU, VK_CONTROL, VK_LWIN, VK_RWIN, VK_SHIFT, key];
    let until = deadline.min(Instant::now() + Duration::from_millis(650));
    let busy = || {
        keys.iter().any(|k| {
            // SAFETY: Only inspect the high bit for the modifiers and the requested key.
            unsafe { GetAsyncKeyState(i32::from(k.0)) < 0 }
        })
    };
    while busy() && Instant::now() < until {
        thread::sleep(Duration::from_millis(16));
    }
    if !State::read().is_some_and(|s| valid(&s)) {
        return Err(CHANGED.into());
    }
    if busy() || Instant::now() >= until {
        return Err("Release shortcut keys and try again".into());
    }
    let events = chord(key);
    // SAFETY: Fixed-size keyboard events. If interrupted after a partial sequence,
    // release only the keys whose down events were successfully enqueued.
    unsafe {
        let send = |events: &[INPUT]| SendInput(events, size_of::<INPUT>() as i32) as usize;
        let sent = send(&events);
        if sent == events.len() {
            return Ok(());
        }
        if (1..events.len()).contains(&sent) {
            send(&events[sent.max(events.len() - sent)..]);
        }
    }
    Err("Windows could not accept the desktop shortcut".into())
}

fn confirm(deadline: Instant, valid: impl Fn(&State) -> bool) -> Result<(), String> {
    let until = deadline.min(Instant::now() + Duration::from_millis(1800));
    while Instant::now() < until {
        thread::sleep(Duration::from_millis(24));
        if State::read().is_some_and(|state| valid(&state)) {
            // Let the shell finish its transition before another step or activation.
            thread::sleep(Duration::from_millis(280));
            return Ok(());
        }
    }
    Err(TIMEOUT.into())
}

#[cfg(test)]
mod tests;
