//! WASAPI shared-mode loopback only. No input endpoint or PCM queue.
use super::{Shared, analyzer::Analyzer};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
            IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
            WAVE_FORMAT_PCM, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole, eRender,
        },
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize,
        },
    },
    core::GUID,
};

const ENDPOINT_CHECK: Duration = Duration::from_secs(1);
const BUFFER_100NS: i64 = 1_000_000; // 100 ms for the 30 Hz polling loop.
const PACKETS_PER_POLL: usize = 32;

pub(super) struct Apartment;

impl Apartment {
    pub(super) fn enter() -> Option<Self> {
        // SAFETY: Only called once on the dedicated worker thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .ok()?;
        Some(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: All clients and interfaces are dropped before this guard.
        unsafe { CoUninitialize() };
    }
}

struct Format {
    rate: u32,
    channels: usize,
    stride: usize,
    float: bool,
}

impl Format {
    /// SAFETY: The pointer must be null or a readable WASAPI mix format
    /// including the trailing bytes specified in its cbSize.
    unsafe fn read(ptr: *const WAVEFORMATEX) -> Option<Self> {
        const IEEE_FLOAT: u16 = 3;
        const EXTENSIBLE: u16 = 0xfffe;
        const PCM_ID: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
        const FLOAT_ID: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
        // SAFETY: Contract above; as_ref also rejects null.
        let header = *unsafe { ptr.as_ref()? };
        let bits = header.wBitsPerSample;
        let tag = header.wFormatTag;
        let float = match tag {
            tag if u32::from(tag) == WAVE_FORMAT_PCM => false,
            IEEE_FLOAT => true,
            EXTENSIBLE if header.cbSize >= 22 => {
                // SAFETY: cbSize covers the packed extension. PCM valid bits
                // are left-aligned, so decode using the full container width.
                let ext = unsafe { ptr.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned() };
                let valid = unsafe { ext.Samples.wValidBitsPerSample };
                let subtype = ext.SubFormat;
                if valid > bits || (subtype != PCM_ID && subtype != FLOAT_ID) {
                    return None;
                }
                subtype == FLOAT_ID
            }
            _ => return None,
        };
        let rate = header.nSamplesPerSec;
        let channels = usize::from(header.nChannels);
        let stride = usize::from(header.nBlockAlign);
        if !(8_000..=384_000).contains(&rate)
            || !(1..=32).contains(&channels)
            || !matches!((float, bits), (true, 32 | 64) | (false, 8 | 16 | 24 | 32))
            || stride != channels * usize::from(bits / 8)
        {
            return None;
        }
        Some(Self {
            rate,
            channels,
            stride,
            float,
        })
    }

    fn mono(&self, frame: &[u8]) -> f32 {
        let width = self.stride / self.channels;
        let sum: f32 = frame
            .chunks_exact(width)
            .map(|sample| {
                let value = match sample {
                    [a] => (f32::from(*a) - 128.) / 128.,
                    [a, b] => f32::from(i16::from_le_bytes([*a, *b])) / 32768.,
                    [a, b, c] => i32::from_le_bytes([0, *a, *b, *c]) as f32 / 2147483648.,
                    [a, b, c, d] if self.float => f32::from_le_bytes([*a, *b, *c, *d]),
                    [a, b, c, d] => i32::from_le_bytes([*a, *b, *c, *d]) as f32 / 2147483648.,
                    [a, b, c, d, e, f, g, h] => {
                        f64::from_le_bytes([*a, *b, *c, *d, *e, *f, *g, *h]) as f32
                    }
                    _ => 0.,
                };
                if value.is_finite() {
                    value.clamp(-1., 1.)
                } else {
                    0.
                }
            })
            .sum();
        sum / self.channels as f32
    }

    /// SAFETY: Non-null, non-silent data must reference at least 'frames'
    /// frames in this format until the function returns.
    unsafe fn feed(
        &self,
        data: *const u8,
        frames: u32,
        capacity: u32,
        flags: u32,
        mut push: impl FnMut(f32),
    ) -> Option<()> {
        if frames > capacity || frames > self.rate / 2 {
            return None;
        }
        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
            for _ in 0..frames {
                push(0.);
            }
            return Some(());
        }
        if data.is_null() {
            return None;
        }
        let len = (frames as usize).checked_mul(self.stride)?;
        // SAFETY: The client owns this packet until ReleaseBuffer; both the
        // packet frame count and bytes per frame have been bounded above.
        let packet = unsafe { std::slice::from_raw_parts(data, len) };
        for frame in packet.chunks_exact(self.stride) {
            push(self.mono(frame));
        }
        Some(())
    }
}

fn endpoint(devices: &IMMDeviceEnumerator) -> Option<(IMMDevice, String)> {
    // SAFETY: Only request the default render endpoint on this COM worker.
    // GetId provides a NUL-terminated string allocated by the task allocator.
    unsafe {
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let id = device.GetId().ok()?;
        if id.is_null() {
            return None;
        }
        let name = id.to_string().ok();
        CoTaskMemFree(Some(id.0.cast()));
        Some((device, name?))
    }
}

fn initialize(client: &IAudioClient) -> Option<Format> {
    // SAFETY: WASAPI owns the format layout and accepts its own mix format
    // in shared mode. The returned allocation is freed on every path.
    unsafe {
        let mix = client.GetMixFormat().ok()?;
        let result = Format::read(mix).and_then(|format| {
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    BUFFER_100NS,
                    0,
                    mix,
                    None,
                )
                .ok()?;
            Some(format)
        });
        CoTaskMemFree(Some(mix.cast()));
        result
    }
}

struct Stream {
    pump: Pump,
    client: IAudioClient,
    devices: IMMDeviceEnumerator,
    endpoint_id: String,
    checked: Instant,
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: Only a started stream is constructed. Stop and both
        // interface releases occur on the worker that created them.
        let _ = unsafe { self.client.Stop() };
    }
}

pub(super) fn open(state: Arc<Shared>) -> Option<impl FnMut() -> Option<[u8; 24]>> {
    // SAFETY: Called only on the dedicated, COM-initialized worker. None
    // of the returned closure's interfaces ever cross a thread boundary.
    let mut stream = unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let (device, endpoint_id) = endpoint(&devices)?;
        if state.stopped() {
            return None;
        }
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
        if state.stopped() {
            return None;
        }
        let format = initialize(&client)?;
        if state.stopped() {
            return None;
        }
        let capacity = client.GetBufferSize().ok()?;
        if capacity == 0 || capacity > format.rate / 2 {
            return None;
        }
        let reader = client.GetService::<IAudioCaptureClient>().ok()?;
        let pump = Pump::new(reader, format, capacity, state);
        if pump.state.stopped() {
            return None;
        }
        client.Start().ok()?;
        Stream {
            pump,
            client,
            devices,
            endpoint_id,
            checked: Instant::now(),
        }
    };
    Some(move || stream.poll())
}

impl Stream {
    fn poll(&mut self) -> Option<[u8; 24]> {
        // Windows may keep the old endpoint alive after an output change.
        if self.checked.elapsed() >= ENDPOINT_CHECK {
            if endpoint(&self.devices)?.1 != self.endpoint_id {
                return None;
            }
            self.checked = Instant::now();
        }
        self.pump.poll()
    }
}

struct Pump {
    state: Arc<Shared>,
    reader: IAudioCaptureClient,
    format: Format,
    capacity: u32,
    analyzer: Analyzer,
    quiet: u32,
}

impl Pump {
    fn new(reader: IAudioCaptureClient, format: Format, capacity: u32, state: Arc<Shared>) -> Self {
        Self {
            state,
            reader,
            analyzer: Analyzer::new(format.rate),
            quiet: format.rate,
            format,
            capacity,
        }
    }

    fn poll(&mut self) -> Option<[u8; 24]> {
        let mut count = 0;
        for _ in 0..PACKETS_PER_POLL {
            if self.state.stopped() {
                return None;
            }
            let frames = self.packet()?;
            if frames == 0 {
                break;
            }
            count += frames;
            if count >= self.capacity {
                break;
            }
        }
        if self.state.stopped() {
            return None;
        }
        // Some endpoints stop delivering packets completely during silence.
        // Flush the FFT once and skip transforms while the mix stays silent.
        if count == 0 && self.quiet < self.format.rate / 4 {
            for _ in 0..self.format.rate / 30 {
                self.analyzer.push(0.);
            }
            self.quiet += self.format.rate / 30;
        }
        if self.quiet >= self.format.rate / 4 {
            return Some([0; 24]);
        }
        Some(self.analyzer.bands())
    }

    fn packet(&mut self) -> Option<u32> {
        let mut data = std::ptr::null_mut();
        let (mut frames, mut flags) = (0, 0);
        // SAFETY: Read and release on a single thread. For a non-empty
        // buffer ReleaseBuffer is called even when feed rejects the packet.
        unsafe {
            if self.reader.GetNextPacketSize().ok()? == 0 {
                return Some(0);
            }
            if self.state.stopped() {
                return None;
            }
            self.reader
                .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                .ok()?;
            if frames == 0 {
                return Some(0);
            }
            if self.state.stopped() {
                self.reader.ReleaseBuffer(frames).ok()?;
                return None;
            }
            let result = self
                .format
                .feed(data, frames, self.capacity, flags, |mono| {
                    self.quiet = if mono == 0. {
                        self.quiet.saturating_add(1)
                    } else {
                        0
                    };
                    self.analyzer.push(mono);
                });
            self.reader.ReleaseBuffer(frames).ok()?;
            result?;
        }
        Some(frames)
    }
}

#[cfg(test)]
mod tests;
