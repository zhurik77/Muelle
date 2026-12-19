//! Two local faces for the retained Dock card, redrawn with the clock.
use super::{ContainerVisual, Gfx, Key, Paint, Result, Vector2, glass_tile, label, system, w};
use crate::gfx::{Ink, LabelBrush};
use windows::{
    UI::Color,
    Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
};

fn centered(
    gfx: &Gfx,
    root: &ContainerVisual,
    line: LabelBrush,
    width: f32,
    middle: f32,
) -> Result<()> {
    let x = (width - line.width) / 2.0;
    let y = middle - line.height / 2.0;
    label(gfx, root, line, x.round(), y.round(), 1.0)
}

pub struct Calendar {
    weekday: String,
    day: String,
    description: String,
}

impl Calendar {
    pub fn today() -> Self {
        Self {
            weekday: system::clock_lines(w!("ddd"))
                .date
                .replace('.', "")
                .to_uppercase(),
            day: system::clock_lines(w!("d")).date,
            description: system::long_date(),
        }
    }
}

impl Paint for Calendar {
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()> {
        let ink = glass_tile(gfx, key, root, size)?;
        let u = size.X.min(size.Y) / 48.0;
        let band = (size.Y * 0.36).round();
        let strip = gfx.compositor.CreateSpriteVisual()?;
        strip.SetSize(Vector2::new(size.X, band))?;
        let red = Color {
            A: 245,
            R: 213,
            G: 48,
            B: 60,
        };
        strip.SetBrush(&gfx.compositor.CreateColorBrushWithColor(red)?)?;
        root.Children()?.InsertAtTop(&strip)?;
        let room = (size.X - 7.0 * u).max(1.0);
        let weekday = gfx.text_brush_fitted(&self.weekday, u, 10.5, true, Ink::Light, room)?;
        let day = gfx.text_brush_fitted(&self.day, u, 21.0, true, ink, room)?;
        centered(gfx, root, weekday, size.X, band / 2.0)?;
        centered(gfx, root, day, size.X, (size.Y + band) / 2.0)
    }

    fn caption(&self, _key: Key) -> String {
        self.description.clone()
    }
}

pub enum Power {
    Battery(system::Battery),
    External,
    Unknown,
}

impl Power {
    pub fn now() -> Self {
        if let Some(battery) = system::battery() {
            return Self::Battery(battery);
        }
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: The call writes into a local structure.
        if unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.ACLineStatus == 1 {
            Self::External
        } else {
            Self::Unknown
        }
    }

    fn value(&self) -> String {
        match self {
            Self::Battery(battery) => format!("{}%", battery.percent),
            Self::External => "AC".into(),
            Self::Unknown => "—".into(),
        }
    }

    pub fn description(&self) -> String {
        format!("{} · {}", crate::strings::text().power_mode, self.value())
    }
}

impl Paint for Power {
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()> {
        let ink = glass_tile(gfx, key, root, size)?;
        let u = size.X.min(size.Y) / 48.0;
        let icon = match self {
            Self::Battery(b) => gfx.battery_brush(b.percent, b.charging, b.saver, 1.4 * u, ink)?,
            Self::External | Self::Unknown => gfx.glyph_brush(&[('\u{E7E8}', 1.0)], u, ink)?,
        };
        let room = (size.X - 5.0 * u).max(1.0);
        let value = gfx.text_brush_fitted(&self.value(), u, 13.0, true, ink, room)?;
        let mid = size.Y / 2.0;
        let (top, bottom) = (mid - value.height / 2.0 - u, mid + icon.height / 2.0 + u);
        centered(gfx, root, icon, size.X, top)?;
        centered(gfx, root, value, size.X, bottom)
    }

    fn caption(&self, _key: Key) -> String {
        self.description()
    }
}

#[cfg(test)]
mod tests {
    use super::{Calendar, Power, system};

    #[test]
    fn calendar_uses_local_weekday_and_day_of_month() {
        let calendar = Calendar::today();
        assert!(!calendar.weekday.is_empty());
        assert!(!calendar.weekday.contains('.'));
        assert!(
            calendar
                .day
                .parse::<u8>()
                .is_ok_and(|d| (1..=31).contains(&d))
        );
        assert!(!calendar.description.is_empty());
    }

    #[test]
    fn power_distinguishes_empty_full_external_and_unknown() {
        for percent in [0, 1, 49, 100] {
            let power = Power::Battery(system::Battery {
                percent,
                charging: true,
                saver: false,
            });
            assert_eq!(power.value(), format!("{percent}%"));
        }
        assert_eq!(Power::External.value(), "AC");
        assert_eq!(Power::Unknown.value(), "—");
    }
}
