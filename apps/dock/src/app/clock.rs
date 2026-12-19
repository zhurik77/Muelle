//! Dock cards share input, drag order, and stacking. Local cards share one
//! minute timer. Weather retains its own network and popup lifecycle.
use super::{
    App, CLOCK_TIMER, HIDE_DELAY_MS, HIDE_TIMER, MenuItem, MenuRequest, MenuTarget, Outside, Stage,
};
use crate::{
    menu,
    weather::{Card, Key, Placement, card_spans, cards_length, event, place_card},
};
use anyhow::Result;
use muelle_config::DockWidget;
use muelle_shell::launcher;
use windows::Win32::{
    Foundation::{HWND, POINT},
    System::SystemInformation::GetLocalTime,
    UI::WindowsAndMessaging::{GetCursorPos, KillTimer, SetTimer},
};

const DATE_SETTINGS: u32 = 1;
const HIDE: u32 = 2;
const HIDE_CALENDAR: u32 = 3;
const HIDE_BATTERY: u32 = 4;
const POWER_SETTINGS: u32 = 5;

const LOCAL: [DockWidget; 3] = [DockWidget::Clock, DockWidget::Calendar, DockWidget::Battery];
pub(super) type Places = [Option<Placement>; LOCAL.len()];

fn slot_for(widget: DockWidget) -> Option<usize> {
    LOCAL.iter().position(|&w| widget == w)
}

#[derive(Default)]
pub(super) struct State {
    slots: [Slot; LOCAL.len()],
    armed: Option<u64>,
    pub(super) drag: Option<CardDrag>,
}

#[derive(Default)]
struct Slot {
    card: Option<Card>,
    hovering: bool,
    /// Suppress retries for just this card until the next minute.
    failed: Option<u64>,
}

impl Slot {
    fn display(&mut self, gfx: &crate::gfx::Gfx, widget: DockWidget, key: Key) -> Result<()> {
        // A move with the Dock must never format dates or query the battery.
        match &mut self.card {
            Some(card) if card.key.same_surface(key) => return card.reposition(key),
            _ if self.failed == Some(key.revision) => return Ok(()),
            _ => {}
        }
        let face: Box<dyn crate::weather::Face> = match widget {
            DockWidget::Calendar => Box::new(crate::clock::Calendar::today()),
            DockWidget::Battery => Box::new(crate::clock::Power::now()),
            _ => Box::new(crate::clock::Face::now(key.placement.compact)),
        };
        match &mut self.card {
            Some(card) => card.update(gfx, key, face.as_ref()),
            None => Card::new(gfx, key, face.as_ref()).map(|card| self.card = Some(card)),
        }
    }
}

/// A card following the pointer along the Dock.
pub(super) struct CardDrag {
    widget: DockWidget,
    /// The cards in the order they would drop in.
    order: Vec<DockWidget>,
    /// Where the card starts along the run of cards, following the pointer.
    at: f32,
    /// `at` and the pointer along the Dock when the drag began.
    from: (f32, f32),
}

/// Where the cards sit this frame, `right` being the Dock's
/// end as magnified and `slide` how far it has slid away.
pub(super) fn card_places(
    stage: &Stage,
    drag: Option<&CardDrag>,
    right: f32,
    slide: f32,
) -> (Option<Placement>, Places) {
    let order = drag.map_or(&stage.key.widgets, |drag| &drag.order);
    let (edge, compact) = (stage.frame.edge, stage.key.weather_compact);
    let run = cards_length(order, stage.icon, edge, compact);
    let (mut weather, mut clock) = (None, Places::default());
    for (widget, start, length) in card_spans(order, stage.icon, edge, compact) {
        let start = match drag {
            Some(drag) if drag.widget == widget => drag.at,
            _ => start,
        };
        let place = place_card(
            stage.frame,
            &stage.layout,
            stage.icon,
            right,
            slide,
            (run, start, length),
        );
        match widget {
            DockWidget::Weather => {
                weather = place.map(|place| Placement {
                    compact: place.compact || compact,
                    ..place
                })
            }
            local => {
                if let Some(i) = slot_for(local) {
                    clock[i] = place;
                }
            }
        }
    }
    (weather, clock)
}

/// The order that puts `widget`, starting `at` along the run, nearest where
/// it would land among the others.
fn order_for(
    cards: &[DockWidget],
    widget: DockWidget,
    at: f32,
    icon: f32,
    edge: muelle_core::frame::DockEdge,
    compact: bool,
) -> Vec<DockWidget> {
    let others: Vec<DockWidget> = cards.iter().copied().filter(|&w| w != widget).collect();
    (0..=others.len())
        .map(|index| {
            let mut order = others.clone();
            order.insert(index, widget);
            order
        })
        .min_by(|a, b| {
            let distance = |order: &[DockWidget]| {
                card_spans(order, icon, edge, compact)
                    .find(|&(w, _, _)| w == widget)
                    .map_or(f32::MAX, |(_, start, _)| (start - at).abs())
            };
            distance(a).total_cmp(&distance(b))
        })
        .unwrap_or_else(|| cards.to_vec())
}

/// The local time to the minute, as one number that changes every minute.
fn minute_now() -> (u64, u32) {
    // SAFETY: Plain query.
    let now = unsafe { GetLocalTime() };
    let stamp = ((u64::from(now.wYear) * 13 + u64::from(now.wMonth)) * 32 + u64::from(now.wDay))
        * 1440
        + u64::from(now.wHour) * 60
        + u64::from(now.wMinute);
    let elapsed = u32::from(now.wSecond) * 1000 + u32::from(now.wMilliseconds);
    (stamp, 60_000 - elapsed.min(59_900) + 50)
}

fn pointer() -> POINT {
    let mut point = POINT::default();
    // SAFETY: Writes only the local point.
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    point
}

/// Always raise the dragged card last, above its siblings.
fn card_raise_order(dragged: Option<DockWidget>) -> [DockWidget; 4] {
    use DockWidget::{Battery, Calendar, Clock, Weather};
    let mut order = [Weather, Clock, Calendar, Battery];
    if let Some(i) = order.iter().position(|&w| Some(w) == dragged) {
        order[i..].rotate_left(1);
    }
    order
}

impl App {
    fn live_card(&self, widget: DockWidget) -> Option<&Card> {
        if widget == DockWidget::Weather {
            self.weather.card.as_ref()
        } else {
            self.clock.slots[slot_for(widget)?].card.as_ref()
        }
    }

    pub(super) fn clock_holds_open(&self) -> bool {
        self.clock.slots.iter().any(|slot| slot.hovering) || self.clock.drag.is_some()
    }

    pub(super) fn raise_cards(&self) {
        let dragged = self.clock.drag.as_ref().map(|drag| drag.widget);
        for widget in card_raise_order(dragged) {
            if let Some(card) = self.live_card(widget) {
                card.raise();
            }
        }
    }

    /// Live card windows ordered top-to-bottom for atomic Z-order placement.
    pub(super) fn card_hwnds_top_down(&self) -> Vec<HWND> {
        let dragged = self.clock.drag.as_ref().map(|drag| drag.widget);
        card_raise_order(dragged)
            .into_iter()
            .rev()
            .filter_map(|widget| self.live_card(widget).map(Card::hwnd))
            .collect()
    }

    pub(super) fn refresh_clock_backdrops(&self) -> Result<()> {
        for card in self.clock.slots.iter().filter_map(|s| s.card.as_ref()) {
            card.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    pub(super) fn clock_resumed(&mut self) {
        for slot in &mut self.clock.slots {
            slot.failed = None;
        }
        self.clock.armed = None;
        self.sync_clock();
    }

    pub(super) fn sync_clock(&mut self) {
        let enabled = [
            self.config.dock_clock,
            self.config.dock_calendar,
            self.config.dock_battery,
        ];
        if !enabled.contains(&true)
            && self.clock.armed.is_none()
            && self.clock.slots.iter().all(|slot| slot.card.is_none())
        {
            return;
        }
        let stage = self.stage.as_ref().filter(|_| self.cards_allowed());
        let (minute, wait) = minute_now();
        let (mut active, mut released, mut left) = (false, false, false);
        for (i, (widget, shown)) in LOCAL.into_iter().zip(enabled).enumerate() {
            let key = stage.filter(|_| shown).and_then(|stage| {
                Some(Key {
                    placement: stage.clock_places[i]?,
                    screen: stage.key.screen,
                    look: stage.key.look,
                    scale: stage.scale,
                    revision: minute,
                    language: crate::strings::language(),
                    temperature_unit: self.config.weather_temperature_unit,
                    style: muelle_config::WeatherStyle::Glass,
                })
            });
            let slot = &mut self.clock.slots[i];
            if let Some(key) = key.filter(|key| key.visible_bounds().is_some()) {
                active = true;
                match slot.display(&self.gfx, widget, key) {
                    Ok(()) => continue,
                    Err(error) => {
                        slot.failed = Some(minute);
                        crate::recovery::graphics_error(&error);
                        muelle_shell::log::line(&format!("tarjeta {widget:?}: {error:#}"));
                    }
                }
            }
            released |= slot.card.take().is_some();
            left |= std::mem::take(&mut slot.hovering);
            if self.clock.drag.as_ref().is_some_and(|d| d.widget == widget) {
                self.clock.drag = None;
            }
        }
        self.sync_clock_timer(active, minute, wait, released);
        if left && self.config.hides_automatically() {
            // SAFETY: Our own window, on its thread.
            unsafe { SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None) };
        }
    }

    fn sync_clock_timer(&mut self, active: bool, minute: u64, wait: u32, released: bool) {
        let arm = active && self.clock.armed != Some(minute);
        if arm {
            self.clock.armed = Some(minute);
            // SAFETY: Our own window, on its thread. Replaces an older timer.
            unsafe { SetTimer(Some(self.input), CLOCK_TIMER, wait, None) };
        } else if !active && self.clock.armed.take().is_some() {
            // SAFETY: Our own window, on its thread.
            unsafe {
                let _ = KillTimer(Some(self.input), CLOCK_TIMER);
            }
        }
        if released || arm {
            self.queue_weather_graphics_trim();
        }
    }

    pub(super) fn clock_tick(&mut self) -> Result<()> {
        // SAFETY: Our own window, on its thread.
        unsafe {
            let _ = KillTimer(Some(self.input), CLOCK_TIMER);
        }
        self.clock_resumed();
        Ok(())
    }

    /// Re-arms the pointer's leave tracking after a menu held it.
    pub(super) fn clock_after_menu(&mut self, pointer: HWND) {
        for slot in &mut self.clock.slots {
            slot.hovering = slot
                .card
                .as_ref()
                .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
        }
    }

    pub(super) fn card_event(&mut self, source: HWND, event: usize) -> Result<Option<Outside>> {
        let Some(widget) = DockWidget::ALL.into_iter().find(|&widget| {
            self.live_card(widget)
                .is_some_and(|card| card.hwnd() == source)
        }) else {
            return Ok(None);
        };
        if event >= event::DRAG_START {
            self.drag_card(widget, event)?;
            return Ok(None);
        }
        if widget == DockWidget::Weather {
            return self.weather_event(source, event);
        }
        if event <= event::ENTER {
            if let Some(i) = slot_for(widget) {
                self.clock.slots[i].hovering = event == event::ENTER;
            }
            self.card_hover(event == event::ENTER)?;
            return Ok(None);
        }
        if self.drag.is_some() || self.drag_over || self.switching {
            return Ok(None);
        }
        let Some(card) = self.live_card(widget) else {
            return Ok(None);
        };
        let r = card.key.placement.bounds;
        let anchor = POINT {
            x: (r.left + r.right) / 2,
            y: r.top,
        };
        if event == event::CLICK {
            match widget {
                DockWidget::Calendar => {
                    crate::ultimate::open("notifications");
                    return Ok(None);
                }
                DockWidget::Battery => {
                    crate::ultimate::open("control");
                    return Ok(None);
                }
                _ => {}
            }
            // What the menu bar's clock opens: the calendar, or the app the
            // user chose for it. The calendar opens where Windows puts it, at
            // the corner of the screen: only the menu bar's clock, at the
            // top, brings it under itself.
            match &self.config.menu_bar_clock_target {
                Some(target)
                    if launcher::open_from(
                        target,
                        launcher::Origin {
                            hwnd: source.0 as isize,
                            x: anchor.x,
                            y: anchor.y,
                        },
                    )
                    .is_ok() => {}
                _ => launcher::open_calendar(),
            }
            return Ok(None);
        }
        let text = crate::strings::text();
        let (title, settings, hide) = match widget {
            DockWidget::Battery => (
                crate::clock::Power::now().description(),
                MenuItem::action(POWER_SETTINGS, text.battery_settings),
                MenuItem::action(HIDE_BATTERY, text.remove_from_dock),
            ),
            _ => (
                muelle_shell::system::long_date(),
                MenuItem::action(DATE_SETTINGS, text.date_time_settings),
                if widget == DockWidget::Calendar {
                    MenuItem::action(HIDE_CALENDAR, text.remove_from_dock)
                } else {
                    MenuItem::action(HIDE, text.hide_clock)
                },
            ),
        };
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Clock,
            items: vec![
                MenuItem::Header(title),
                MenuItem::Separator,
                settings,
                MenuItem::Separator,
                hide,
            ],
            anchor,
            placement: menu::Placement::Above,
            look: card.key.look,
        })))
    }

    pub(super) fn clock_command(&mut self, command: u32) -> Result<Option<Outside>> {
        Ok(match command {
            DATE_SETTINGS => Some(Outside::Open("ms-settings:dateandtime".into())),
            POWER_SETTINGS => Some(Outside::Open("ms-settings:powersleep".into())),
            HIDE | HIDE_CALENDAR | HIDE_BATTERY => {
                let (name, enabled) = match command {
                    HIDE_CALENDAR => ("dockCalendar", &mut self.config.dock_calendar),
                    HIDE_BATTERY => ("dockBattery", &mut self.config.dock_battery),
                    _ => ("dockClock", &mut self.config.dock_clock),
                };
                muelle_config::update_preferences(
                    &muelle_config::default_path(),
                    serde_json::Map::from_iter([(name.to_owned(), false.into())]),
                )?;
                *enabled = false;
                self.sync_clock();
                self.refresh_dock()?;
                self.hide_if_unused()?;
                None
            }
            _ => None,
        })
    }

    fn drag_card(&mut self, widget: DockWidget, event: usize) -> Result<()> {
        let Some(stage) = &mut self.stage else {
            self.clock.drag = None;
            return Ok(());
        };
        let along = stage.to_dock(pointer()).0;
        let (edge, compact) = (stage.frame.edge, stage.key.weather_compact);
        match event {
            event::DRAG_START if !(self.drag.is_some() || self.drag_over || self.switching) => {
                let order = stage.key.widgets.clone();
                let Some((_, start, _)) =
                    card_spans(&order, stage.icon, edge, compact).find(|&(w, _, _)| w == widget)
                else {
                    return Ok(());
                };
                self.clock.drag = Some(CardDrag {
                    widget,
                    order,
                    at: start,
                    from: (start, along),
                });
                if let Some(card) = self.live_card(widget) {
                    card.raise();
                }
            }
            event::DRAG_MOVE => {
                let Some(drag) = self
                    .clock
                    .drag
                    .as_mut()
                    .filter(|drag| drag.widget == widget)
                else {
                    return Ok(());
                };
                let length = crate::weather::card_spans(&[widget], stage.icon, edge, compact)
                    .next()
                    .map_or(0.0, |(_, _, length)| length);
                let room = (cards_length(&drag.order, stage.icon, edge, compact) - length).max(0.0);
                drag.at = (drag.from.0 + along - drag.from.1).clamp(0.0, room);
                drag.order = order_for(&drag.order, widget, drag.at, stage.icon, edge, compact);
            }
            event::DROP => {
                let Some(drag) = self.clock.drag.take() else {
                    return Ok(());
                };
                if drag.order != stage.key.widgets {
                    // Hidden cards keep their place after the shown ones.
                    let mut saved = drag.order.clone();
                    for &w in self.config.dock_widget_order.iter().chain(&DockWidget::ALL) {
                        if w != DockWidget::Unknown && !saved.contains(&w) {
                            saved.push(w);
                        }
                    }
                    // The same cards fill the same run: the stage stands.
                    stage.key.widgets = drag.order;
                    self.config.dock_widget_order = saved.clone();
                    if let Err(error) = muelle_config::update_preferences(
                        &muelle_config::default_path(),
                        serde_json::Map::from_iter([(
                            "dockWidgetOrder".to_owned(),
                            serde_json::to_value(&saved)?,
                        )]),
                    ) {
                        muelle_shell::log::line(&format!("orden de las tarjetas: {error:#}"));
                    }
                }
            }
            event::DRAG_CANCEL => self.clock.drag = None,
            _ => return Ok(()),
        }
        self.render()
    }
}

#[cfg(test)]
mod tests {
    use super::{card_raise_order, order_for};
    use muelle_config::DockWidget::{Battery, Calendar, Clock, Weather};
    use muelle_core::frame::DockEdge;

    #[test]
    fn each_card_can_be_raised_and_dragged_across_all_the_others() {
        let all = [Weather, Clock, Calendar, Battery];
        assert_eq!(card_raise_order(None), all);
        for card in all {
            let raised = card_raise_order(Some(card));
            assert_eq!(raised.last(), Some(&card));
            assert!(all.iter().all(|w| raised.contains(w)));
            for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
                let end = crate::weather::cards_length(&all, 48.0, edge, false);
                assert_eq!(
                    order_for(&all, card, 0.0, 48.0, edge, false).first(),
                    Some(&card)
                );
                assert_eq!(
                    order_for(&all, card, end, 48.0, edge, false).last(),
                    Some(&card)
                );
            }
        }
    }

    #[test]
    fn a_dragged_card_lands_on_the_side_it_is_dropped_on() {
        let icon = 48.0;
        for edge in [DockEdge::Bottom, DockEdge::Left] {
            let cards = [Weather, Clock];
            // Pulled to the very start, the clock goes first; barely moved,
            // it stays; the weather pulled to the end goes last.
            assert_eq!(
                order_for(&cards, Clock, 0.0, icon, edge, false),
                [Clock, Weather]
            );
            let clock_start = crate::weather::card_spans(&cards, icon, edge, false)
                .nth(1)
                .map_or(0.0, |(_, start, _)| start);
            assert_eq!(
                order_for(&cards, Clock, clock_start - 4.0, icon, edge, false),
                [Weather, Clock]
            );
            assert_eq!(
                order_for(&[Clock, Weather], Weather, 0.0, icon, edge, false),
                [Weather, Clock]
            );
            let end = crate::weather::cards_length(&cards, icon, edge, false);
            assert_eq!(
                order_for(&cards, Weather, end, icon, edge, false),
                [Clock, Weather]
            );
        }
    }
}
