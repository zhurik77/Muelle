//! One output reader shared by every display. Frames scale existing bars.
pub(super) mod compact;

use anyhow::Result;
use muelle_shell::{audio_meter, spectrum, system};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use windows::{
    UI::{Color, Composition::ShapeVisual},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::PostMessageW,
    },
};
use windows_numerics::Vector3;

use super::{MUSIC_LEVELS_CHANGED, MenuBar, paint::rgba};

pub(super) struct Spectrum {
    watch: spectrum::Watch,
    pending: Arc<AtomicBool>,
}

impl Spectrum {
    fn new(window: isize) -> Option<Self> {
        let pending = Arc::new(AtomicBool::new(false));
        let queued = pending.clone();
        let watch = spectrum::Watch::new(move || {
            if queued.swap(true, Ordering::Relaxed) {
                return;
            }
            // SAFETY: Post a wakeup only, no data pointers. MenuBar stops
            // the watcher before destroying its window.
            let result = unsafe {
                PostMessageW(
                    Some(HWND(window as *mut _)),
                    MUSIC_LEVELS_CHANGED,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
            if result.is_err() {
                queued.store(false, Ordering::Relaxed);
            }
        })?;
        Some(Self { watch, pending })
    }

    fn levels(&self) -> [u8; 12] {
        self.pending.store(false, Ordering::Relaxed);
        let frame = self.watch.frame();
        compact::columns(frame.bands, frame.available)
    }
}

impl MenuBar {
    fn wants_music_levels(&self) -> bool {
        self.look.as_ref().is_some_and(|look| {
            compact::active(
                self.shown(),
                look.widgets.music_visualizer && !self.music_bars.is_empty(),
                look.track.as_ref().is_some_and(|track| track.playing),
                look.status
                    .volume
                    .is_some_and(|volume| !volume.muted && volume.percent > 0),
            )
        })
    }

    pub(crate) fn sync_music_meter(&mut self) {
        // `lend` temporarily removes the primary Look while updating mirrors.
        if self.mirror.is_some() || self.look.is_none() {
            return;
        }
        let enabled = self.widgets.music_visualizer && self.media_enabled;
        let active = enabled
            && system::animations_enabled()
            && (self.wants_music_levels() || self.mirrors.iter().any(Self::wants_music_levels));
        if enabled && self.widgets.audio_spectrum {
            self.music_meter = None;
            if !active {
                self.spectrum = None;
            } else if self.spectrum.is_none() {
                self.spectrum = Spectrum::new(self.hwnd.0 as isize);
            }
            let _ = self.music_levels_changed();
            return;
        }
        self.spectrum = None;
        if !enabled {
            self.music_meter = None;
            return;
        }
        if active && self.music_meter.is_none() {
            self.music_meter = audio_meter::Watch::new(self.hwnd.0 as isize, MUSIC_LEVELS_CHANGED);
        }
        if let Some(meter) = &self.music_meter
            && (meter.set_active(active) || active)
        {
            // Also seed newly rebuilt visuals when the peak is steady.
            let _ = self.music_levels_changed();
        }
    }

    pub fn music_levels_changed(&mut self) -> Result<()> {
        if self.widgets.audio_spectrum {
            let columns = self.spectrum.as_ref().map_or([0; 12], Spectrum::levels);
            for bar in std::iter::once(&*self).chain(&self.mirrors) {
                let values = if bar.wants_music_levels() {
                    columns
                } else {
                    [0; 12]
                };
                paint_spectrum(&bar.music_bars, values)?;
            }
            return Ok(());
        }
        let levels = self
            .music_meter
            .as_ref()
            .map_or([0; 4], audio_meter::Watch::levels);
        self.paint_music_levels(levels)?;
        for mirror in &self.mirrors {
            mirror.paint_music_levels(levels)?;
        }
        Ok(())
    }

    fn paint_music_levels(&self, levels: [u8; 4]) -> Result<()> {
        paint_levels(
            &self.music_bars,
            if self.wants_music_levels() {
                levels
            } else {
                [0; 4]
            },
        )
    }
}

pub(super) fn paint_levels(bars: &[ShapeVisual], levels: [u8; 4]) -> Result<()> {
    for (bar, level) in bars.iter().zip(levels) {
        bar.SetScale(Vector3::new(
            1.0,
            0.2 + f32::from(level.min(32)) * 0.025,
            1.0,
        ))?;
    }
    Ok(())
}

pub(super) fn paint_spectrum(bars: &[ShapeVisual], columns: [u8; 12]) -> Result<()> {
    for (bar, value) in bars.iter().zip(columns) {
        let height = 0.12 + 0.88 * (f32::from(value) / 255.);
        bar.SetScale(Vector3::new(1., height, 1.))?;
    }
    Ok(())
}

/// A horizontal gradient across the frequency axis. Use darker ink on
/// translucent light surfaces to retain contrast at small sizes.
pub(super) fn tint(index: usize, light: bool, playing: bool) -> Color {
    let [low, mid, high] = if light {
        [[0, 115, 145], [74, 73, 198], [190, 31, 119]]
    } else {
        [[71, 235, 221], [157, 167, 255], [255, 116, 188]]
    };
    let t = index as f32 * 2. / 11.;
    let (a, b, weight) = if t < 1. {
        (low, mid, t)
    } else {
        (mid, high, t - 1.)
    };
    let at = |i: usize| (a[i] as f32 * (1. - weight) + b[i] as f32 * weight).round() as u8;
    rgba(at(0), at(1), at(2), if playing { 255 } else { 145 })
}
