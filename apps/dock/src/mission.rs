//! An on-demand STA keeps enumeration, icon loading and DWM work off the dock.
mod desktops;
mod layout;
mod model;
mod paint;
mod sources;
mod view;

use crate::thumbnails::Thumbnails;
use anyhow::{Context, Result};
use desktops::Desktops;
use layout::{Rect, Tile};
use model::{Selection, View, matches_query};
use muelle_shell::{launcher, log, system};
use sources::Source;
use std::{cell::Cell, process::Command};
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::ValidateRect,
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            LibraryLoader::GetModuleHandleW,
            Threading::CreateMutexW,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
                VK_TAB,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{Owned, PCWSTR, w},
};
const CLASS: PCWSTR = w!("MuelleMissionControl");
const REPAINT: u32 = WM_APP + 100;
thread_local! {static ACTIVE:Cell<bool>=const{Cell::new(false)};}

pub fn launch() {
    let result =
        std::env::current_exe().and_then(|exe| Command::new(exe).arg("--mission-control").spawn());
    match result {
        Ok(process) => {
            // SAFETY: Allow only this freshly launched local UI to take focus.
            unsafe {
                let _ = AllowSetForegroundWindow(process.id());
            }
        }
        Err(e) => log::line(&format!("Mission Control: {e}")),
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: Paired with a successful CoInitializeEx in run.
        unsafe {
            CoUninitialize();
        }
    }
}
struct Host(HWND);
impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: Owned window on its creating thread.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

pub fn run() -> Result<()> {
    // SAFETY: Before creating any windows or COM objects in this worker.
    let _single = unsafe {
        let mutex = Owned::new(CreateMutexW(
            None,
            false,
            w!("Local\\Muelle.MissionControl"),
        )?);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(other) = FindWindowW(CLASS, None) {
                let _ = PostMessageW(Some(other), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        mutex
    };
    let _com = Apartment;
    if let Err(e) = overview() {
        log::line(&format!("Mission Control: {e}"));
        task_view();
    }
    Ok(())
}

fn task_view() {
    // SAFETY: Avoid sending Win+Tab while any other shortcut is held.
    if [VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN, VK_MENU, VK_TAB]
        .iter()
        .all(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) >= 0 })
    {
        launcher::open_task_view();
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: The handler never borrows overview state. Paint and activation can
    // be sent reentrantly by the shell while querying another window.
    unsafe {
        match msg {
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                let _ = PostMessageW(Some(hwnd), REPAINT, WPARAM(0), LPARAM(0));
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_ACTIVATE if wp.0 & 0xffff != 0 => ACTIVE.set(true),
            WM_ACTIVATE if ACTIVE.get() => PostQuitMessage(0),
            WM_CLOSE | WM_DISPLAYCHANGE | WM_DPICHANGED => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

fn host(screen: &windows::Win32::Foundation::RECT) -> Result<Host> {
    // SAFETY: The class and procedure live for the worker lifetime.
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            anyhow::bail!("Cannot register overview");
        }
        Ok(Host(CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Mission Control"),
            WS_POPUP,
            screen.left,
            screen.top,
            screen.right - screen.left,
            screen.bottom - screen.top,
            None,
            None,
            Some(instance),
            None,
        )?))
    }
}

fn overview() -> Result<()> {
    let mut point = POINT::default();
    // SAFETY: Valid out pointer.
    let _ = unsafe { GetCursorPos(&mut point) };
    let display = system::monitor_at(point)
        .or_else(system::primary_monitor)
        .context("No display")?;
    let host = host(&display.screen)?;
    let mut overview = Overview::new(host.0, display)?;
    overview.refresh();
    overview.draw()?;
    // SAFETY: Our own valid window, paint can now be presented.
    unsafe {
        let _ = ShowWindow(host.0, SW_SHOW);
        let _ = SetForegroundWindow(host.0);
        if GetForegroundWindow() != host.0 {
            anyhow::bail!("Cannot focus overview");
        }
        SetTimer(Some(host.0), 1, 1800, None);
    }
    let choice = overview.pump()?;
    // Retire thumbnail registrations before activating a source or changing desktops.
    overview.live.sync(&[]);
    overview.strip.sync(&[]);
    // SAFETY: The window outlives its resources.
    unsafe {
        let _ = ShowWindow(host.0, SW_HIDE);
    }
    overview.perform(choice);
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Window(usize),
    Desktop(usize),
    Add,
    Task,
    Filter,
    Exit,
    Next,
    Previous,
    None,
}
#[cfg(test)]
#[test]
fn click_must_begin_and_finish_on_the_same_unchanged_target() {
    assert_eq!(
        released(Some(Target::Window(0)), Target::Window(1)),
        Target::None
    );
    assert_eq!(released(None, Target::Add), Target::None);
    assert_eq!(released(Some(Target::None), Target::None), Target::Exit);
    assert_eq!(
        released(Some(Target::Desktop(1)), Target::Desktop(1)),
        Target::Desktop(1)
    );
}
fn released(pressed: Option<Target>, hit: Target) -> Target {
    if pressed != Some(hit) {
        return Target::None;
    }
    if hit == Target::None {
        Target::Exit
    } else {
        hit
    }
}
struct Overview {
    hwnd: HWND,
    canvas: paint::Canvas,
    w: i32,
    h: i32,
    desktops: Desktops,
    sources: Vec<Source>,
    visible: Vec<usize>,
    view: View,
    tiles: Vec<Tile>,
    live: Thumbnails,
    strip: Thumbnails,
    select: Selection,
    query: String,
    local_only: bool,
    hover: Target,
    pressed: Option<Target>,
    ru: bool,
}
impl Overview {
    fn new(hwnd: HWND, m: system::Monitor) -> Result<Self> {
        let w = m.screen.right - m.screen.left;
        let h = m.screen.bottom - m.screen.top;
        let scale = m.scale.min(w as f32 / 640.).min(h as f32 / 480.);
        let canvas = paint::Canvas::new(hwnd, w, h, scale)?;
        let config = muelle_config::load(&muelle_config::default_path())
            .ok()
            .flatten()
            .unwrap_or_default();
        use muelle_config::Language;
        let ru = matches!(config.language, Language::Ru)
            || (config.language == Language::Auto
                && matches!(system::ui_language(), system::UiLanguage::Russian));
        let desktops = Desktops::read();
        let view = View::new(w, h, scale, desktops.items.len(), desktops.current);
        Ok(Self {
            hwnd,
            canvas,
            w,
            h,
            desktops,
            sources: Vec::new(),
            visible: Vec::new(),
            view,
            tiles: Vec::new(),
            live: Thumbnails::new(hwnd),
            strip: Thumbnails::new(hwnd),
            select: Selection::default(),
            query: String::new(),
            local_only: false,
            hover: Target::None,
            pressed: None,
            ru,
        })
    }

    fn refresh(&mut self) {
        let selected = self.selected().map(|s| s.hwnd);
        self.desktops = Desktops::read();
        self.view = View::new(
            self.w,
            self.h,
            self.canvas.scale,
            self.desktops.items.len(),
            self.desktops.current,
        );
        self.sources = sources::collect(&self.desktops, self.hwnd.0 as isize);
        self.filter(selected);
    }
    fn filter(&mut self, keep: Option<isize>) {
        self.visible = self
            .sources
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                !self.local_only || s.desktop.is_none_or(|i| i == self.desktops.current)
            })
            .filter(|(_, s)| matches_query(&s.title, &s.app, &self.query))
            .map(|(i, _)| i)
            .collect();
        let index = self
            .visible
            .iter()
            .position(|&i| Some(self.sources[i].hwnd) == keep)
            .unwrap_or(0);
        self.select
            .jump(index, self.visible.len(), self.view.capacity);
        self.hover = Target::None;
        self.arrange();
    }
    fn arrange(&mut self) {
        self.pressed = None;
        let sizes: Vec<_> = self.page().iter().map(|&i| self.sources[i].size).collect();
        self.tiles = layout::arrange(self.view.area, &sizes, self.canvas.scale);
    }
    fn page(&self) -> &[usize] {
        let start = (self.select.page * self.view.capacity).min(self.visible.len());
        &self.visible[start..(start + self.view.capacity).min(self.visible.len())]
    }
    fn selected(&self) -> Option<&Source> {
        self.page()
            .get(self.select.index)
            .map(|&i| &self.sources[i])
    }
    fn perform(&self, target: Target) {
        let result = match target {
            Target::Task => {
                task_view();
                return;
            }
            Target::Add => self.desktops.create(),
            Target::Desktop(i) => self.desktops.switch_to(i),
            Target::Window(n) => {
                let Some(s) = self
                    .page()
                    .get(n)
                    .map(|&i| &self.sources[i])
                    .filter(|s| s.is_current())
                else {
                    return;
                };
                let index = self
                    .desktops
                    .index_for(s.hwnd)
                    .or(s.desktop)
                    .unwrap_or(self.desktops.current);
                self.desktops.switch_to(index).map(|()| {
                    if s.is_current() {
                        launcher::activate(&[s.hwnd]);
                    }
                })
            }
            _ => return,
        };
        if let Err(error) = result {
            log::line(&format!("Mission Control: {error}"));
            task_view();
        }
    }

    fn pump(&mut self) -> Result<Target> {
        let mut m = MSG::default();
        loop {
            // SAFETY: Single-threaded message queue owned by this process.
            let r = unsafe { GetMessageW(&mut m, None, 0, 0) }.0;
            if r <= 0 {
                return Ok(Target::Exit);
            }
            if m.hwnd == self.hwnd
                && let Some(target) = self.event(&m)?
            {
                match target {
                    Target::Filter => {
                        self.local_only = !self.local_only;
                        self.filter(None);
                        self.draw()?;
                    }
                    Target::Next | Target::Previous => {
                        let next = if target == Target::Next {
                            self.select.page + 1
                        } else {
                            self.select.page.saturating_sub(1)
                        };
                        let first = next * self.view.capacity;
                        if first < self.visible.len() {
                            self.select
                                .jump(first, self.visible.len(), self.view.capacity);
                            self.arrange();
                            self.draw()?;
                        }
                    }
                    Target::None => {}
                    _ => return Ok(target),
                }
                continue;
            }
            // SAFETY: Translate keyboard messages for text input in any keyboard layout.
            unsafe {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
    fn event(&mut self, m: &MSG) -> Result<Option<Target>> {
        let hit = || self.hit(m.lParam.0 as i16 as i32, (m.lParam.0 >> 16) as i16 as i32);
        match m.message {
            WM_LBUTTONDOWN => {
                self.pressed = Some(hit());
                return Ok(Some(Target::None));
            }
            WM_LBUTTONUP => {
                let target = hit();
                return Ok(Some(released(self.pressed.take(), target)));
            }
            WM_MOUSEMOVE => {
                let target = hit();
                if self.hover == target {
                    return Ok(Some(Target::None));
                }
                self.hover = target;
                if let Target::Window(i) = target {
                    self.select.index = i;
                }
            }
            WM_MOUSEWHEEL => {
                return Ok(Some(if (m.wParam.0 >> 16) as i16 > 0 {
                    Target::Previous
                } else {
                    Target::Next
                }));
            }
            WM_KEYDOWN => {
                if let Some(action) = self.key(m.wParam.0) {
                    if action == Target::None {
                        self.draw()?;
                    }
                    return Ok(Some(action));
                }
                return Ok(None);
            }
            WM_CHAR => {
                if let Some(ch) = char::from_u32(m.wParam.0 as u32).filter(|c| !c.is_control())
                    && self.query.len() < 160
                {
                    self.query.push(ch);
                    self.filter(None);
                } else {
                    return Ok(Some(Target::None));
                }
            }
            WM_TIMER => {
                // F5 refreshes newly opened apps. Remove stale targets promptly.
                if !self.sources.iter().any(Source::needs_refresh) {
                    return Ok(Some(Target::None));
                }
                self.refresh();
            }
            REPAINT => {}
            _ => return Ok(None),
        }
        self.draw()?;
        Ok(Some(Target::None))
    }
    fn key(&mut self, key: usize) -> Option<Target> {
        // SAFETY: Synchronous key states on this thread.
        let (ctrl, shift) = unsafe {
            (
                GetKeyState(VK_CONTROL.0 as i32) < 0,
                GetKeyState(VK_SHIFT.0 as i32) < 0,
            )
        };
        let count = self.visible.len();
        self.hover = Target::None;
        match key {
            27 if self.query.is_empty() => return Some(Target::Exit),
            27 | 8 => {
                if key == 27 {
                    self.query.clear();
                } else {
                    self.query.pop();
                }
                self.filter(None);
            }
            13 if count > 0 => return Some(Target::Window(self.select.index)),
            9 => {
                self.select
                    .step(if shift { -1 } else { 1 }, count, self.view.capacity);
                self.arrange();
            }
            33 => return Some(Target::Previous),
            34 => return Some(Target::Next),
            37 | 39 if ctrl => {
                let next =
                    self.desktops
                        .current
                        .checked_add_signed(if key == 37 { -1 } else { 1 })?;
                return (next < self.desktops.items.len()).then_some(Target::Desktop(next));
            }
            37..=40 if !self.tiles.is_empty() => {
                let (dx, dy) = match key {
                    37 => (-1, 0),
                    38 => (0, -1),
                    39 => (1, 0),
                    _ => (0, 1),
                };
                self.select.index = layout::neighbor(&self.tiles, self.select.index, dx, dy);
            }
            49..=57 if ctrl && key - 49 < self.desktops.items.len() => {
                return Some(Target::Desktop(key - 49));
            }
            76 if ctrl => return Some(Target::Filter),
            116 => self.refresh(),
            _ => return None,
        }
        Some(Target::None)
    }
}
