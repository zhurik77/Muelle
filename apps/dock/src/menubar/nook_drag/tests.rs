use super::*;
use windows::{
    Win32::{
        System::Ole::{DROPEFFECT_COPY, OleInitialize, OleUninitialize},
        UI::{
            Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName},
            WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP},
        },
    },
    core::{HSTRING, w},
};

fn bounds() -> RECT {
    RECT {
        left: -1920,
        top: -300,
        right: 0,
        bottom: -265,
    }
}

#[test]
fn music_can_replace_the_idle_nook_but_usage_is_never_a_file_target() {
    let hits = [
        IslandHit {
            bounds: (810., 0., 960., 35.),
            action: IslandAction::Toggle(Island::Music),
        },
        IslandHit {
            bounds: (960., 0., 1080., 35.),
            action: IslandAction::Toggle(Island::Usage),
        },
    ];
    let music = music_notch(bounds(), &hits);
    assert!(inside(music, &POINTL { x: -975, y: -280 }));
    assert!(!inside(music, &POINTL { x: -950, y: -280 }));
    assert!(music_notch(bounds(), &hits[1..]).is_none());
}

#[test]
fn only_the_rendered_nook_opens_on_the_correct_screen() {
    let other = [(700., 900., Action::Ultimate("control"))];
    assert!(notch(bounds(), &other).is_none());
    assert!(notch(bounds(), &[]).is_none());
    let zones = [other[0], (902.5, 1017.5, Action::Ultimate("nook"))];
    let area = notch(bounds(), &zones);
    for (x, y, expected) in [
        (-1018, -300, false),
        (-1017, -300, true),
        (-903, -266, true),
        (-902, -266, false),
        (-960, -265, false),
        (-960, -301, false),
        (960, 12, false),
    ] {
        assert_eq!(inside(area, &POINTL { x, y }), expected);
    }
}

struct Ole;

impl Drop for Ole {
    fn drop(&mut self) {
        // SAFETY: Each test initializes OLE on its own thread.
        unsafe { OleUninitialize() };
    }
}

#[test]
fn a_real_shell_drag_opens_once_and_the_bar_never_accepts_the_drop() -> Result<()> {
    // SAFETY: All OLE objects are confined to this thread and dropped before OLE.
    unsafe { OleInitialize(None)? };
    let _ole = Ole;
    let path = HSTRING::from(std::env::current_exe()?.as_os_str());
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&path, None)? };
    let files: IDataObject = unsafe { item.BindToHandler(None, &BHID_DataObject)? };
    thread_local! { static OPENS: Cell<usize> = const { Cell::new(0) }; }
    let zone = Rc::new(Cell::new(Some(bounds())));
    let target = target(zone.clone(), |page| {
        OPENS.set(OPENS.get() + usize::from(page == "nook-files"));
    });
    let point = POINTL { x: -960, y: -280 };
    let keys = MODIFIERKEYS_FLAGS::default();
    let mut effect = DROPEFFECT_COPY;
    // SAFETY: Synthetic callbacks with live shell interfaces, no actual input.
    unsafe {
        target.DragEnter(None, keys, point, &mut effect)?;
        assert_eq!(effect, DROPEFFECT_NONE);
        target.DragLeave()?;
        target.DragEnter(&files, keys, POINTL::default(), &mut effect)?;
        assert_eq!(OPENS.get(), 0);
        for _ in 0..5 {
            effect = DROPEFFECT_COPY;
            target.DragOver(keys, point, &mut effect)?;
            assert_eq!(effect, DROPEFFECT_NONE);
        }
        assert_eq!(OPENS.get(), 1);
        effect = DROPEFFECT_COPY;
        target.Drop(&files, keys, point, &mut effect)?;
        assert_eq!(effect, DROPEFFECT_NONE);
        target.DragEnter(&files, keys, point, &mut effect)?;
        assert_eq!(OPENS.get(), 2);
        target.DragLeave()?;
        zone.set(None);
        target.DragEnter(&files, keys, point, &mut effect)?;
        target.DragLeave()?;
        assert_eq!(OPENS.get(), 2);
    }
    Ok(())
}

#[test]
fn registration_is_released_before_destroying_the_bar() -> Result<()> {
    // SAFETY: Own hidden window on this test's OLE thread.
    unsafe { OleInitialize(None)? };
    let _ole = Ole;
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )?
    };
    let registration = Registration::new(hwnd)?;
    assert!(Registration::new(hwnd).is_err());
    let zone = registration.zone.clone();
    registration.update(bounds(), &[(902., 1018., Action::Ultimate("nook"))], &[]);
    assert!(zone.get().is_some());
    drop(registration);
    assert!(zone.get().is_none());
    drop(Registration::new(hwnd)?);
    unsafe { DestroyWindow(hwnd)? };
    Ok(())
}
