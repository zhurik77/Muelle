//! Ephemeral, read-only previews for the visible notification panel.
//! Unpackaged builds normally lack the listener capability. Never ask for
//! access here: the front end can always offer the system panel instead.

#[derive(serde::Serialize)]
pub struct Notice {
    id: u32,
    at: i64,
    app: String,
    title: String,
    body: String,
}

fn preview(input: &str, limit: usize) -> String {
    let clean: String = input
        .chars()
        .filter(|c| {
            (!c.is_control() || c.is_whitespace())
                && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    let line = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().nth(limit).is_none() {
        return line;
    }
    let prefix = line
        .chars()
        .take(limit.saturating_sub(1))
        .collect::<String>();
    format!("{}…", prefix.trim_end())
}

fn unix_ms(ticks: i64) -> Option<i64> {
    let elapsed = ticks.checked_sub(116_444_736_000_000_000)?;
    (elapsed >= 0).then_some(elapsed / 10_000)
}

fn newest(items: impl Iterator<Item = Notice>) -> Vec<Notice> {
    let mut list: Vec<_> = items.collect();
    list.sort_unstable_by_key(|notice| std::cmp::Reverse((notice.at, notice.id)));
    list.truncate(10);
    list
}

fn read_toast(item: windows::UI::Notifications::UserNotification) -> Option<Notice> {
    use windows::UI::Notifications::KnownNotificationBindings;

    let visual = item.Notification().ok()?.Visual().ok()?;
    let binding = visual
        .GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?)
        .ok()?;
    let elements = binding.GetTextElements().ok()?;
    let text = |index| {
        elements
            .GetAt(index)
            .ok()?
            .Text()
            .ok()
            .map(|s| s.to_string_lossy())
    };
    let title = preview(&text(0)?, 96);
    if title.is_empty() {
        return None;
    }
    let app = item
        .AppInfo()
        .and_then(|a| a.DisplayInfo())
        .and_then(|info| info.DisplayName())
        .map(|s| preview(&s.to_string_lossy(), 48))
        .unwrap_or_default();
    Some(Notice {
        id: item.Id().ok()?,
        at: unix_ms(item.CreationTime().ok()?.UniversalTime)?,
        app,
        title,
        body: preview(&text(1).unwrap_or_default(), 160),
    })
}

fn read_list() -> Option<Vec<Notice>> {
    use windows::UI::Notifications::{
        Management::{
            UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access,
        },
        NotificationKinds,
    };
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: constructed once per successful initialization on this worker.
            unsafe { RoUninitialize() };
        }
    }
    // SAFETY: all WinRT objects drop before returning from this synchronous worker.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.ok()?;
    let _apartment = Apartment;
    let listener = Listener::Current().ok()?;
    if listener.GetAccessStatus().ok()? != Access::Allowed {
        return None;
    }
    let operation = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .ok()?;
    let started = std::time::Instant::now();
    while operation.Status().ok()? == windows_future::AsyncStatus::Started {
        if started.elapsed() > std::time::Duration::from_secs(2) {
            let _ = operation.Cancel();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let rows = operation.GetResults().ok()?;
    let items = (0..rows.Size().ok()?).filter_map(|index| read_toast(rows.GetAt(index).ok()?));
    Some(newest(items))
}

#[tauri::command]
pub async fn center_notices(window: tauri::WebviewWindow) -> Option<Vec<Notice>> {
    let active = || window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false);
    if window.label() != "center" || !active() {
        return None;
    }
    let rows = tauri::async_runtime::spawn_blocking(read_list)
        .await
        .ok()??;
    active().then_some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_preview_and_drops_unsafe_controls_without_splitting_unicode() {
        assert_eq!(preview(" \u{202e}Привет\n🌱\0", 8), "Привет 🌱");
        assert_eq!(preview("  one   two  ", 4), "one…");
        assert_eq!(preview("\u{2066} \r\n\u{2069}", 16), "");
    }

    #[test]
    fn windows_ticks_are_checked_and_converted_to_javascript_millis() {
        assert_eq!(unix_ms(116_444_736_012_349_999), Some(1234));
        assert_eq!(unix_ms(i64::MIN), None);
        assert_eq!(unix_ms(0), None);
    }

    #[test]
    fn only_recent_notifications_reach_the_ui() {
        let rows = (1..=20).map(|id| Notice {
            id,
            at: i64::from(id),
            app: "App".into(),
            title: "Test".into(),
            body: String::new(),
        });
        let list = newest(rows);
        assert_eq!(list.len(), 10);
        assert_eq!(list[0].id, 20);
        assert_eq!(list[9].id, 11);
    }
}
