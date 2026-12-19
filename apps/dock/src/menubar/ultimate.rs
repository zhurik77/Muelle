//! Additional menu-bar controls. Everything is measured in screen pixels and
//! taken out of the same free spans as the music island and walking mascot.

use super::{Action, HEIGHT, HIT_SLOP, ITEM_GAP, Language, Look, MenuBar, Span, paint::add_visual};
use crate::gfx::{Gfx, Ink, LabelBrush};
use anyhow::Result;
use windows::{
    UI::Composition::{CompositionRoundedRectangleGeometry, ShapeVisual, VisualCollection},
    core::Interface,
};
use windows_numerics::Vector2;

const FULL: f32 = 340.0;
const COMPACT: f32 = 172.0;
const IDLE: f32 = 98.0;
const EDGE: f32 = 8.0;

fn max_notch(style: muelle_config::NookStyle, monitor: bool) -> f32 {
    use muelle_config::NookStyle::*;
    match (style, monitor) {
        (_, false) | (Minimal, _) => IDLE,
        (Compact, true) => COMPACT,
        (Full, true) => FULL,
    }
}

type Zone = (f32, f32, Action);

fn hover_at(zones: &[Zone], x: f32) -> Option<(f32, f32)> {
    zones.iter().find_map(|&(left, right, action)| {
        let menu = matches!(
            action,
            Action::Ultimate(_) | Action::Notifications | Action::QuickSettings
        );
        (menu && x >= left && x < right).then_some((left, right))
    })
}

/// One composition layer below the text. Pointer moves within the same menu
/// perform no composition calls and never rebuild text or tray brushes.
#[derive(Default)]
pub(super) struct Hover {
    shape: Option<(ShapeVisual, CompositionRoundedRectangleGeometry)>,
    pointer: Option<f32>,
    span: Option<(f32, f32)>,
}

impl Hover {
    pub(super) fn prepare(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        look: &Look,
    ) -> Result<()> {
        if !look.widgets.ultimate {
            *self = Self::default();
            return Ok(());
        }
        let px = |value: f32| (value * look.scale).round();
        let shape = super::paint::retained_rounded_box(
            &gfx.compositor,
            layers,
            0.0,
            px(2.0),
            (look.screen.right - look.screen.left) as f32,
            px(HEIGHT) - px(2.0) * 2.0,
            px(6.0),
            super::pressed_fill(look.light),
            None,
        )?;
        shape.0.SetOpacity(0.0)?;
        self.shape = Some(shape);
        self.span = None;
        Ok(())
    }

    pub(super) fn restore(&mut self, zones: &[Zone]) -> Result<()> {
        self.update(zones, self.pointer).map(|_| ())
    }

    /// True only when entering a menu from outside. The caller registers for
    /// WM_MOUSELEAVE so that a stationary bar never retains stale highlights.
    pub(super) fn update(&mut self, zones: &[Zone], x: Option<f32>) -> Result<bool> {
        let Some((visual, geometry)) = &self.shape else {
            return Ok(false);
        };
        let previous = self.span;
        let next = x.and_then(|x| hover_at(zones, x));
        self.pointer = x.filter(|_| next.is_some());
        if previous == next {
            return Ok(false);
        }
        if let Some((left, right)) = next {
            geometry.SetOffset(Vector2::new(left.round(), 0.0))?;
            geometry.SetSize(Vector2::new((right - left).round(), visual.Size()?.Y))?;
            visual.SetOpacity(1.0)?;
        } else {
            visual.SetOpacity(0.0)?;
        }
        self.span = next;
        Ok(previous.is_none() && next.is_some())
    }
}

// Keep a named secondary clock next to the local time. No plugin-specific
// identifiers, paths, or commands are interpreted here.
pub(super) fn clock_label(line: &str) -> bool {
    let Some((name, time)) = line.rsplit_once(' ') else {
        return false;
    };
    !name.is_empty()
        && matches!(
            time.as_bytes(),
            [b'0'..=b'1', b'0'..=b'9', b':', b'0'..=b'5', b'0'..=b'9']
                | [b'2', b'0'..=b'3', b':', b'0'..=b'5', b'0'..=b'9']
        )
}

/// Bound the optional tray icons before they encroach on the centre. If the
/// island is off, keep only the gap after the application name.
pub(super) fn status_limit(look: &Look, width: f32, left_end: f32) -> f32 {
    let min = left_end + (ITEM_GAP * look.scale).round();
    if !look.widgets.island {
        return min;
    }
    let logical = width / look.scale;
    if super::notch::active(look) {
        let reserved = super::notch::reserve(look, logical);
        return min.max(width / 2. + ((reserved / 2. + EDGE) * look.scale).ceil());
    }
    let reserved = match (look.monitor.is_some(), logical) {
        (true, w) if w >= 1280.0 => FULL,
        (true, w) if w >= 830.0 => COMPACT,
        _ => IDLE,
    };
    min.max(width / 2.0 + ((reserved / 2.0 + EDGE) * look.scale).ceil())
}

fn reserve_notch(
    gaps: &mut Vec<(f32, f32)>,
    middle: f32,
    scale: f32,
    monitor: bool,
) -> Option<Span> {
    let index = gaps.iter().position(|&(a, b)| a < middle && middle < b)?;
    let (a, b) = gaps[index];
    let span = notch_in(Span { left: a, right: b }, middle, scale, monitor)?;
    gaps.splice(index..=index, [(a, span.left), (span.right, b)]);
    Some(span)
}

/// Reserve this same footprint when arranging separate AI counters first.
pub(super) fn notch_in(bounds: Span, middle: f32, scale: f32, monitor: bool) -> Option<Span> {
    let room = (middle - bounds.left).min(bounds.right - middle);
    let half = [FULL, COMPACT, IDLE]
        .into_iter()
        .filter(|&w| monitor || w == IDLE)
        .map(|w| (w * scale / 2.0).round())
        .find(|&w| w <= room)?;
    Some(Span {
        left: middle - half,
        right: middle + half,
    })
}

// Fixed columns prevent a changing percentage or rate from shifting text.
fn reading_count(widths: &[f32; 4], room: f32, scale: f32) -> usize {
    let fits = |pair: &[f32], slot: f32| pair.iter().all(|&w| w <= (slot * scale).floor());
    if room < (136.0 * scale).round() || !fits(&widths[..2], 64.0) {
        0
    } else if room >= (304.0 * scale).round() && fits(&widths[2..], 76.0) {
        4
    } else {
        2
    }
}

struct Row<'a> {
    gfx: &'a Gfx,
    layers: &'a VisualCollection,
    scale: f32,
    ink: Ink,
}

impl Row<'_> {
    fn px(&self, logical: f32) -> f32 {
        (logical * self.scale).round()
    }

    fn label(&self, item: &LabelBrush, x: f32) -> Result<()> {
        let y = ((self.px(HEIGHT) - item.height) / 2.0 - self.px(1.2)).round();
        add_visual(
            &self.gfx.compositor,
            self.layers,
            &item.brush.cast()?,
            x.round(),
            y,
            item.width,
            item.height,
        )?;
        Ok(())
    }

    fn notch(&self, span: Span) -> Result<()> {
        let c = &self.gfx.compositor;
        let height = self.px(HEIGHT);
        let mask = self.gfx.island_mask(span.width(), height, self.scale)?;
        let black = c.CreateMaskBrush()?;
        black.SetSource(&c.CreateColorBrushWithColor(super::rgba(0, 0, 0, 255))?)?;
        black.SetMask(&mask)?;
        add_visual(
            c,
            self.layers,
            &black.cast()?,
            span.left.round(),
            0.0,
            span.width(),
            height,
        )?;
        Ok(())
    }

    fn readings(&self, lines: &[String; 4], span: Span, on_black: bool) -> Result<bool> {
        let ink = if on_black { Ink::Light } else { self.ink };
        let label = |index: usize| {
            self.gfx
                .text_brush_sized(&lines[index], self.scale, 12.0, false, ink)
        };
        let labels = [label(0)?, label(1)?, label(2)?, label(3)?];
        let widths = labels.each_ref().map(|brush| brush.width);
        let count = reading_count(&widths, span.width() - self.px(32.0), self.scale);
        let centers = match count {
            4 => [-118.0, -50.0, 30.0, 110.0],
            2 => [-34.0, 34.0, 0.0, 0.0],
            _ => return Ok(false),
        };
        let mid = (span.left + span.right) / 2.0;
        for (item, center) in labels.iter().zip(centers).take(count) {
            self.label(item, mid + self.px(center) - item.width / 2.0)?;
        }
        if count == 4 {
            let color = if ink == Ink::Light { 255 } else { 0 };
            let divider = self
                .gfx
                .compositor
                .CreateColorBrushWithColor(super::rgba(color, color, color, 80))?;
            add_visual(
                &self.gfx.compositor,
                self.layers,
                &divider.cast()?,
                mid - self.px(12.0),
                self.px(8.0),
                self.px(1.0).max(1.0),
                self.px(12.0),
            )?;
        }
        Ok(true)
    }
}

fn menu_titles(language: Language) -> [&'static str; 4] {
    match language {
        Language::Ru => ["Окна", "Обзор", "Пространства", "Настройки"],
        Language::Es => ["Ventanas", "Mission Control", "Espacios", "Ajustes"],
        Language::Fr => ["Fenêtres", "Mission Control", "Espaces", "Réglages"],
        Language::Pt => ["Janelas", "Mission Control", "Espaços", "Ajustes"],
        _ => ["Windows", "Mission Control", "Spaces", "Settings"],
    }
}

impl MenuBar {
    pub(super) fn draw_ultimate(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        layers: &VisualCollection,
        gaps: &mut Vec<(f32, f32)>,
        paired_clock: Option<usize>,
    ) -> Result<()> {
        let row = Row {
            gfx,
            layers,
            scale: look.scale,
            ink: if look.light { Ink::Dark } else { Ink::Light },
        };
        let middle = (look.screen.right - look.screen.left) as f32 / 2.0;
        let style = if look.widgets.nook {
            look.widgets.nook_style
        } else {
            muelle_config::NookStyle::Full
        };
        let limit = row.px(max_notch(style, look.monitor.is_some())) / 2.0;
        // The unified notch already reserved the entire row, including its
        // readings. A crowded bar must never spill them onto the glass.
        let unified = super::notch::active(look);
        let mut readings_drawn = unified || style == muelle_config::NookStyle::Minimal;
        if look.widgets.island
            && !unified
            && self.triggers_span.width() <= 0.0
            && let Some(mut span) = reserve_notch(gaps, middle, row.scale, look.monitor.is_some())
        {
            span.left = span.left.max(middle - limit);
            span.right = span.right.min(middle + limit);
            row.notch(span)?;
            if !readings_drawn && let Some(lines) = &look.monitor {
                readings_drawn = row.readings(lines, span, true)?;
            }
            self.zones.push((
                span.left,
                span.right,
                Action::Ultimate(if look.widgets.nook { "nook" } else { "control" }),
            ));
        }
        let titles = menu_titles(look.language);
        for (title, panel) in titles
            .into_iter()
            .zip(["windows", "mission", "spaces", "settings"])
        {
            let item = gfx.text_brush_sized(title, row.scale, 13.0, false, row.ink)?;
            if let Some(x) =
                super::plugins::place_label(&mut gaps[..1], item.width, row.px(ITEM_GAP))
            {
                row.label(&item, x)?;
                self.zones.push((
                    x - row.px(HIT_SLOP),
                    x + item.width + row.px(HIT_SLOP),
                    Action::Ultimate(panel),
                ));
            }
        }
        if !readings_drawn && let Some(lines) = &look.monitor {
            self.adjacent_readings(&row, gaps, lines)?;
        }
        for (index, line) in look.plugins.iter().enumerate() {
            if Some(index) == paired_clock {
                continue;
            }
            let item = gfx.text_brush_sized(line, row.scale, 12.0, false, row.ink)?;
            if let Some(x) = super::plugins::place_label(gaps, item.width, row.px(ITEM_GAP)) {
                row.label(&item, x)?;
                self.zones.push((
                    x - row.px(HIT_SLOP),
                    x + item.width + row.px(HIT_SLOP),
                    Action::Ultimate("plugins"),
                ));
            }
        }
        Ok(())
    }

    // Keep media controls intact. Put readings alongside only if a complete
    // pair fits, and leave the rest of the gap available to the mascot.
    fn adjacent_readings(
        &mut self,
        row: &Row,
        gaps: &mut [(f32, f32)],
        lines: &[String; 4],
    ) -> Result<()> {
        for width in [FULL, COMPACT] {
            let width = row.px(width);
            let Some((a, _)) = gaps
                .iter_mut()
                .rev()
                .find(|(a, b)| *b - *a >= width + row.px(ITEM_GAP))
            else {
                continue;
            };
            let span = Span {
                left: *a + row.px(EDGE),
                right: *a + row.px(EDGE) + width,
            };
            if row.readings(lines, span, false)? {
                self.zones
                    .push((span.left, span.right, Action::Ultimate("control")));
                *a = span.right;
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
