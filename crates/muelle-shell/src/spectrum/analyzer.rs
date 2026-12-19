//! Streaming mono spectrum for the notch. Only the 24 display levels leave
//! the capture worker. The rolling buffer and FFT scratch space are reused.

use std::f32::consts::TAU;

const BANDS: usize = 24;
const LOW_HZ: f32 = 40.;
const HIGH_HZ: f32 = 16_000.;

// Complex numbers as (real, imaginary).
type Complex = (f32, f32);

pub(super) struct Analyzer {
    samples: Vec<f32>,
    cursor: usize,
    window: Vec<f32>,
    reversed: Vec<usize>,
    roots: Vec<Complex>,
    bins: Vec<Complex>,
    edges: [usize; BANDS + 1],
}

impl Analyzer {
    /// Size the FFT for at most 12 Hz per bin (4096 samples at 48 kHz).
    /// A Hann window overlaps consecutive 30 Hz frames to soften transients.
    pub(super) fn new(rate: u32) -> Self {
        let rate = match rate {
            8000..=384_000 => rate,
            _ => 48_000,
        };
        let n = rate.div_ceil(12).next_power_of_two().max(1024) as usize;
        let step = TAU / n as f32;
        let window = (0..n)
            .map(|i| 0.5 - 0.5 * (step * i as f32).cos())
            .collect();
        let reversed = (0..n)
            .map(|i| i.reverse_bits() >> (usize::BITS - n.ilog2()))
            .collect();
        let roots = (0..n / 2)
            .map(|k| {
                let (sin, cos) = (-step * k as f32).sin_cos();
                (cos, sin)
            })
            .collect();
        let high = HIGH_HZ.min(rate as f32 * 0.5);
        let mut edges = std::array::from_fn(|i| {
            let hz = LOW_HZ * (high / LOW_HZ).powf(i as f32 / BANDS as f32);
            (hz * n as f32 / rate as f32).round() as usize
        });
        // At unusual sample rates the lowest cutoffs can round to the same
        // bin. Widen toward the bass so the Nyquist boundary stays fixed.
        for i in (0..BANDS).rev() {
            edges[i] = edges[i].min(edges[i + 1] - 1);
        }
        Self {
            samples: vec![0.; n],
            cursor: 0,
            window,
            reversed,
            roots,
            bins: vec![(0., 0.); n],
            edges,
        }
    }

    /// Supply one normalized sample from the output mix.
    pub(super) fn push(&mut self, mono: f32) {
        self.samples[self.cursor] = if mono.is_finite() {
            mono.clamp(-1., 1.)
        } else {
            0.
        };
        self.cursor = (self.cursor + 1) & (self.samples.len() - 1);
    }

    /// Logarithmic bass-to-treble bars, 0..255. Integrate power over each
    /// band to preserve tones straddling FFT bins. Ignore levels below
    /// -72 dBFS or more than 60 dB below the strongest band in this frame.
    pub(super) fn bands(&mut self) -> [u8; BANDS] {
        let n = self.samples.len();
        for (i, &destination) in self.reversed.iter().enumerate() {
            let sample = self.samples[(self.cursor + i) & (n - 1)];
            self.bins[destination] = (sample * self.window[i], 0.);
        }
        transform(&mut self.bins, &self.roots);

        // A unit sine contributes 3*N²/16 to the positive half of the
        // unscaled FFT after Hann windowing (mean square window = 3/8).
        let gain = 16. / (3. * n as f32 * n as f32);
        let levels: [f32; BANDS] = std::array::from_fn(|i| {
            let power: f32 = self.bins[self.edges[i]..self.edges[i + 1]]
                .iter()
                .map(|&(re, im)| re * re + im * im)
                .sum();
            10. * (power * gain).max(1e-8).log10()
        });
        let peak = levels.iter().copied().fold(-80., f32::max);
        let floor = (peak - 60.).max(-72.);
        levels.map(|db| ((db - floor) * (255. / -floor)).round().clamp(0., 255.) as u8)
    }
}

/// Iterative radix-2 FFT. Input is in bit-reversed order, output is in
/// increasing frequency order. Twiddle factors are shared across stages.
fn transform(bins: &mut [Complex], roots: &[Complex]) {
    let n = bins.len();
    let mut width = 2;
    while width <= n {
        let half = width / 2;
        let stride = n / width;
        for chunk in bins.chunks_exact_mut(width) {
            let (left, right) = chunk.split_at_mut(half);
            for (i, (a, b)) in left.iter_mut().zip(right).enumerate() {
                let (cos, sin) = roots[i * stride];
                let re = b.0 * cos - b.1 * sin;
                let im = b.0 * sin + b.1 * cos;
                *b = (a.0 - re, a.1 - im);
                *a = (a.0 + re, a.1 + im);
            }
        }
        width *= 2;
    }
}

#[cfg(test)]
mod tests;
