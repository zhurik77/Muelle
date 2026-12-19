//! Reveal the file shelf on a file drag. Only the shelf can receive files.
use super::{Action, Island, IslandAction, IslandHit};
use std::{cell::Cell, rc::Rc};
use windows::{
    Win32::{
        Foundation::{HWND, POINTL, RECT, S_OK},
        System::{
            Com::IDataObject,
            Ole::{
                DROPEFFECT, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop,
                RevokeDragDrop,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
    },
    core::{Ref, Result, implement},
};

/// One per bar, including mirrored displays. The OLE callbacks share only
/// the rendered notch rectangle with the UI thread, never an app borrow.
pub(super) struct Registration {
    hwnd: HWND,
    zone: Rc<Cell<Option<RECT>>>,
}

impl Registration {
    pub(super) fn new(hwnd: HWND) -> Result<Self> {
        let zone = Rc::new(Cell::new(None));
        let target = target(zone.clone(), crate::ultimate::open);
        // SAFETY: Live UI window on the dock's OLE thread. OLE retains the target.
        unsafe { RegisterDragDrop(hwnd, &target)? };
        Ok(Self { hwnd, zone })
    }

    pub(super) fn update(&self, bounds: RECT, zones: &[(f32, f32, Action)], music: &[IslandHit]) {
        self.zone
            .set(notch(bounds, zones).or_else(|| music_notch(bounds, music)));
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.zone.set(None);
        // SAFETY: Called by MenuBar::drop before destroying the window.
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
        }
    }
}

fn notch(bounds: RECT, zones: &[(f32, f32, Action)]) -> Option<RECT> {
    let (left, right, _) = zones
        .iter()
        .find(|zone| zone.2 == Action::Ultimate("nook"))?;
    Some(RECT {
        left: bounds.left + left.ceil() as i32,
        right: bounds.left + right.ceil() as i32,
        ..bounds
    })
}

fn music_notch(bounds: RECT, hits: &[IslandHit]) -> Option<RECT> {
    let hit = hits
        .iter()
        .find(|hit| matches!(hit.action, IslandAction::Toggle(Island::Music)))?;
    let (left, top, right, bottom) = hit.bounds;
    Some(RECT {
        left: bounds.left + left.ceil() as i32,
        right: bounds.left + right.ceil() as i32,
        top: bounds.top + top.ceil() as i32,
        bottom: bounds.bottom.min(bounds.top + bottom.ceil() as i32),
    })
}

fn inside(zone: Option<RECT>, point: &POINTL) -> bool {
    zone.is_some_and(|r| {
        (r.left..r.right).contains(&point.x) && (r.top..r.bottom).contains(&point.y)
    })
}

#[implement(IDropTarget)]
struct NookDrag {
    zone: Rc<Cell<Option<RECT>>>,
    armed: Cell<bool>,
    open: fn(&'static str),
}

fn target(zone: Rc<Cell<Option<RECT>>>, open: fn(&'static str)) -> IDropTarget {
    NookDrag {
        zone,
        armed: Cell::new(false),
        open,
    }
    .into()
}

fn refuse(effect: *mut DROPEFFECT) {
    // SAFETY: OLE supplies the writable effect for the duration of this call.
    if let Some(effect) = unsafe { effect.as_mut() } {
        *effect = DROPEFFECT_NONE;
    }
}

impl IDropTarget_Impl for NookDrag_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: Ask only for format support. Never materialize or retain
        // the data object, file names, or a token for the source.
        self.armed.set(
            self.zone.get().is_some()
                && data.ok().is_ok_and(|data| unsafe {
                    data.QueryGetData(&crate::drop::file_format()) == S_OK
                }),
        );
        self.DragOver(keys, point, effect)
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        refuse(effect);
        if self.armed.get() && inside(self.zone.get(), point) {
            self.armed.set(false);
            (self.open)("nook-files");
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.armed.set(false);
        Ok(())
    }

    fn Drop(
        &self,
        _data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        refuse(effect);
        self.DragLeave()
    }
}

#[cfg(test)]
mod tests;
