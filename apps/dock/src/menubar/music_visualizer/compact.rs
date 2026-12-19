//! Compact visualizer metrics are shared by both island styles.
pub(crate) struct Layout {
    pub count: usize,
    pub bar_width: f32,
    pitch: f32,
    scale: f32,
}

impl Layout {
    pub fn new(scale: f32, spectrum: bool) -> Self {
        let bar_width = (scale * 2.).round().max(2.);
        Self {
            count: if spectrum { 12 } else { 4 },
            bar_width,
            pitch: if spectrum {
                (scale * 3.).max(bar_width + 1.)
            } else {
                bar_width * 2.
            },
            scale,
        }
    }

    pub fn x(&self, index: usize) -> f32 {
        (self.pitch * index as f32).round()
    }

    pub fn width(&self) -> f32 {
        self.x(self.count - 1) + self.bar_width
    }

    pub fn room(&self) -> f32 {
        if self.count == 4 {
            // Maintain the existing compact title width at fractional DPI.
            (22. * self.scale).round()
        } else {
            self.width() + (8. * self.scale).round()
        }
    }
}

/// Keep narrow peaks visible, even when only one of the paired bins has energy.
pub(super) fn columns(bands: [u8; 24], available: bool) -> [u8; 12] {
    if !available {
        return [0; 12];
    }
    std::array::from_fn(|i| bands[i * 2].max(bands[i * 2 + 1]))
}

pub(super) fn active(shown: bool, rendered: bool, playing: bool, audible: bool) -> bool {
    shown && rendered && playing && audible
}

#[cfg(test)]
mod tests;
