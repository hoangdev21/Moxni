//! WinMM capture on one worker. The driver owns each queued header until
//! WHDR_DONE. No callback ever refers to the Rust thread or palette.
use super::*;
use std::cell::UnsafeCell;
use windows_sys::Win32::{
    Media::Audio::*,
    System::Threading::{CreateEventW, WaitForSingleObject},
};

const CHUNK: usize = 1600; // 100 ms at 16 kHz
const HEADER: u32 = size_of::<WAVEHDR>() as u32;
const NO_INPUT: &str = "Không nghe rõ tiếng nói. Nhấn F6 để thử lại.";
const DEVICE: &str = "Không mở được micro. Kiểm tra thiết bị mặc định và quyền micro của ứng dụng desktop trong Windows.";
const LONG: &str = "Câu lệnh dài quá 15 giây. Hãy thử câu ngắn hơn.";
#[repr(C, align(8))]
struct Header(UnsafeCell<WAVEHDR>);
struct Buffer {
    header: Box<Header>,
    samples: Box<UnsafeCell<[i16; CHUNK]>>,
}
struct Device {
    handle: HWAVEIN,
    event: HANDLE,
    buffers: Vec<Buffer>,
}
impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                waveInReset(self.handle);
                for b in self.buffers.drain(..) {
                    if waveInUnprepareHeader(self.handle, b.header.0.get(), HEADER) != 0 {
                        // Never free memory that a faulty driver might still access.
                        std::mem::forget(b);
                    }
                }
                if waveInClose(self.handle) != 0 {
                    return;
                }
            }
            CloseHandle(self.event);
        }
    }
}
impl Device {
    fn format() -> WAVEFORMATEX {
        WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as _,
            nChannels: 1,
            nSamplesPerSec: 16000,
            nAvgBytesPerSec: 32000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        }
    }
    fn open() -> Result<Self> {
        let format = Self::format();
        unsafe {
            let event = CreateEventW(null(), 0, 0, null());
            if event.is_null() {
                return Err(DEVICE);
            }
            let mut device = Self {
                handle: null_mut(),
                event,
                buffers: Vec::with_capacity(6),
            };
            if waveInOpen(
                &mut device.handle,
                WAVE_MAPPER,
                &format,
                event as usize,
                0,
                CALLBACK_EVENT,
            ) != 0
            {
                return Err(DEVICE);
            }
            for _ in 0..6 {
                let samples = Box::new(UnsafeCell::new([0i16; CHUNK]));
                let header = Box::new(Header(UnsafeCell::new(WAVEHDR {
                    lpData: samples.get().cast(),
                    dwBufferLength: (CHUNK * 2) as _,
                    ..Default::default()
                })));
                let ptr = header.0.get();
                if waveInPrepareHeader(device.handle, ptr, HEADER) != 0 {
                    return Err(DEVICE);
                }
                device.buffers.push(Buffer { header, samples });
                if waveInAddBuffer(device.handle, ptr, HEADER) != 0 {
                    return Err(DEVICE);
                }
            }
            if waveInStart(device.handle) != 0 {
                return Err(DEVICE);
            }
            Ok(device)
        }
    }
}

#[derive(Default)]
struct Gate {
    frames: usize,
    first: Option<usize>,
    last: usize,
    voiced: usize,
    peak: i32,
}
impl Gate {
    fn push(&mut self, frame: &[i16]) {
        self.frames += 1;
        let mut sum = 0i64;
        for &s in frame {
            let s = i32::from(s);
            self.peak = self.peak.max(s.abs());
            sum += i64::from(s) * i64::from(s);
        }
        if sum > 180 * 180 * frame.len() as i64 && !frame.is_empty() {
            self.first.get_or_insert(self.frames - 1);
            self.voiced += 1;
            self.last = self.frames;
        }
    }
    fn ended(&self) -> bool {
        (self.voiced >= 8 && self.frames >= self.last + 45)
            || (self.voiced < 8 && self.frames >= 250)
    }
    fn finish(self, audio: &[i16]) -> Result<Vec<u8>> {
        if self.voiced < 8 || self.peak < 500 {
            return Err(NO_INPUT);
        }
        let start = self.first.unwrap_or_default().saturating_sub(12) * 320;
        let end = ((self.last + 15) * 320).min(audio.len());
        if start >= end {
            return Err(NO_INPUT);
        }
        let gain = (20000.0 / self.peak as f32).clamp(1.0, 6.0);
        let pcm = &audio[start..end];
        let size = (pcm.len() * 2) as u32;
        let mut data = Vec::with_capacity(size as usize + 44);
        data.extend(b"RIFF");
        data.extend((size + 36).to_le_bytes());
        data.extend(b"WAVEfmt ");
        data.extend(16u32.to_le_bytes());
        data.extend([1, 0, 1, 0]);
        data.extend(16000u32.to_le_bytes());
        data.extend(32000u32.to_le_bytes());
        data.extend([2, 0, 16, 0]);
        data.extend(b"data");
        data.extend(size.to_le_bytes());
        for &s in pcm {
            data.extend(((s as f32 * gain) as i16).to_le_bytes());
        }
        Ok(data)
    }
}

pub static LEVEL: AtomicUsize = AtomicUsize::new(0);
pub fn record(id: usize) -> Result<Vec<u8>> {
    if !current(id) {
        return Err(CANCEL);
    }
    let mut gate = Gate::default();
    let mut audio = Vec::with_capacity(16000 * 15);
    pump(
        || current(id),
        || STOP.load(Ordering::Acquire) == id,
        |samples| {
            LEVEL.store(
                samples
                    .iter()
                    .map(|v| v.unsigned_abs() as usize / 90)
                    .max()
                    .unwrap_or(0)
                    .min(100),
                Ordering::Relaxed,
            );
            audio.extend_from_slice(samples);
            for frame in samples.chunks(320) {
                gate.push(frame);
            }
            if audio.len() >= 15 * 16000 {
                return Err(LONG);
            }
            Ok(gate.ended())
        },
    )?;
    gate.finish(&audio)
}

fn pump(
    valid: impl Fn() -> bool,
    stop: impl Fn() -> bool,
    mut accept: impl FnMut(&[i16]) -> Result<bool>,
) -> Result<()> {
    if !valid() {
        return Err(CANCEL);
    }
    let device = Device::open()?;
    let mut index = 0;
    let mut draining = None;
    let mut received = Instant::now();
    loop {
        if !valid() {
            return Err(CANCEL);
        }
        if received.elapsed() >= Duration::from_secs(3) {
            return Err(DEVICE);
        }
        let stopping = stop();
        unsafe {
            if stopping && draining.is_none() {
                if waveInReset(device.handle) != 0 {
                    return Err(DEVICE);
                }
                draining = Some(device.buffers.len());
            }
            let b = &device.buffers[index];
            let ptr = b.header.0.get();
            // The aligned header makes the flags at offset 24 naturally aligned.
            let flags = std::ptr::read_volatile(std::ptr::addr_of!((*ptr).dwFlags));
            if flags & WHDR_DONE == 0 {
                if stopping {
                    break;
                }
                if WaitForSingleObject(device.event, 40) == WAIT_FAILED {
                    return Err(DEVICE);
                }
                continue;
            }
            let count = ((*ptr).dwBytesRecorded as usize / 2).min(CHUNK);
            if count == 0 {
                if stopping {
                    break;
                }
                return Err(DEVICE);
            }
            let samples = &(&*b.samples.get())[..count];
            received = Instant::now();
            if accept(samples)? {
                break;
            }
            if !stopping && waveInAddBuffer(device.handle, ptr, HEADER) != 0 {
                return Err(DEVICE);
            }
            index = (index + 1) % device.buffers.len();
            if let Some(left) = draining.as_mut() {
                *left -= 1;
                if *left == 0 || count < CHUNK {
                    break;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub fn fixture(samples: &[i16]) -> Result<Vec<u8>> {
    let mut gate = Gate::default();
    for frame in samples.chunks(320) {
        gate.push(frame)
    }
    gate.finish(samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "queries format support only, never starts recording"]
    fn device_support() {
        let result = unsafe {
            waveInOpen(
                null_mut(),
                WAVE_MAPPER,
                &Device::format(),
                0,
                0,
                WAVE_FORMAT_QUERY,
            )
        };
        assert_eq!(
            result, 0,
            "Default microphone does not advertise 16 kHz mono PCM"
        );
    }
    #[test]
    fn silence_and_click_rejected() {
        let mut samples = vec![0i16; 80000];
        samples[4000] = i16::MIN;
        assert!(fixture(&samples).is_err());
        let mut gate = Gate::default();
        for f in samples.chunks(320) {
            gate.push(f);
        }
        assert!(gate.ended());
    }
    #[test]
    fn endpoint_and_wav() {
        let mut gate = Gate::default();
        let mut samples = vec![];
        for n in 0..105 {
            let frame = [if (40..60).contains(&n) { 1000 } else { 0 }; 320];
            assert!(!gate.ended());
            gate.push(&frame);
            samples.extend(frame);
        }
        assert!(gate.ended());
        let wav = gate.finish(&samples).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(wav.len(), 44 + (12 + 20 + 15) * 640);
        assert_eq!(
            u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize,
            wav.len() - 44
        );
    }
}

pub enum Speech {
    Start,
    End(Vec<u8>),
    TooLong,
}
#[derive(Default)]
struct Segment {
    data: Vec<i16>,
    gate: Gate,
    talking: bool,
    overflow: bool,
}
impl Segment {
    fn feed(&mut self, samples: &[i16], emit: &mut impl FnMut(Speech)) {
        for frame in samples.chunks(320) {
            self.gate.push(frame);
            if !self.overflow {
                self.data.extend_from_slice(frame)
            }
            let quiet = self.gate.frames - self.gate.last;
            if !self.talking && self.gate.voiced >= 8 && self.gate.peak >= 500 {
                self.talking = true;
                emit(Speech::Start);
            }
            if !self.talking && self.gate.frames >= 25 {
                let keep = self.data.len().saturating_sub(12 * 320);
                self.data.drain(..keep);
                self.gate = Gate::default();
                for frame in self.data.chunks(320) {
                    self.gate.push(frame)
                }
            } else if self.talking && quiet >= 30 {
                let segment = std::mem::take(self);
                if !segment.overflow
                    && let Ok(wav) = segment.gate.finish(&segment.data)
                {
                    emit(Speech::End(wav))
                }
            } else if !self.overflow && self.data.len() >= 240000 {
                self.data.clear();
                self.overflow = true;
                emit(Speech::TooLong);
            }
        }
    }
}
pub fn stream(
    valid: impl Fn() -> bool,
    level: impl Fn(usize),
    mut emit: impl FnMut(Speech),
) -> Result<()> {
    let mut segment = Segment::default();
    pump(
        valid,
        || false,
        |samples| {
            let peak = samples
                .iter()
                .map(|s| s.unsigned_abs() as usize)
                .max()
                .unwrap_or(0);
            level((peak / 90).min(100));
            segment.feed(samples, &mut emit);
            Ok(false)
        },
    )
}

#[test]
fn live_splits_two_turns_and_bounds_silence() {
    let mut segment = Segment::default();
    let mut starts = 0;
    let mut ends = 0;
    let mut emit = |v| match v {
        Speech::Start => starts += 1,
        Speech::End(w) => {
            assert!(w.len() < 48000);
            ends += 1
        }
        Speech::TooLong => panic!(),
    };
    for _ in 0..2 {
        for _ in 0..80 {
            segment.feed(&[0; 1600], &mut emit)
        }
        assert!(segment.data.len() <= 8000);
        for _ in 0..5 {
            segment.feed(&[1000; 1600], &mut emit)
        }
        for _ in 0..7 {
            segment.feed(&[0; 1600], &mut emit)
        }
    }
    assert_eq!((starts, ends), (2, 2));
}
#[test]
fn live_ignores_overflow_until_pause_then_recovers() {
    let mut segment = Segment::default();
    let mut events = Vec::new();
    for (frames, amplitude) in [(900, 1000), (35, 0), (20, 1000), (35, 0)] {
        for _ in 0..frames {
            segment.feed(&[amplitude; 320], &mut |e| events.push(e));
            assert!(segment.data.len() <= 240000);
        }
    }
    assert!(matches!(
        &events[..],
        [
            Speech::Start,
            Speech::TooLong,
            Speech::Start,
            Speech::End(_)
        ]
    ));
}

#[test]
#[ignore = "requires synthetic cmd5.wav, Whisper and local CUDA model"]
fn live_voice_and_screen() {
    let path = PathBuf::from(std::env::var_os("MOXNI_VOICE_TEST").unwrap());
    let wav = std::fs::read(path.join("cmd5.wav")).unwrap();
    let mut pcm: Vec<_> = wav[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| i16::from_le_bytes(*s))
        .collect();
    pcm.resize(pcm.len() + 16000, 0);
    let mut segment = Segment::default();
    let mut utterances = Vec::new();
    for block in pcm.chunks(CHUNK) {
        segment.feed(block, &mut |e| {
            if let Speech::End(w) = e {
                utterances.push(w)
            }
        });
    }
    assert_eq!(utterances.len(), 1);
    let (q, ok) = live_text(utterances.pop().unwrap(), || true).unwrap();
    assert!(ok && q.contains("màn hình"));
    let image = vision::fixture_image("Microsoft Excel");
    let answer = engine::live_answer(ai::generation(), &q, image, &[], |_| {});
    engine::stop();
    println!("Live voice {q} => {answer:?}");
    assert!(answer.unwrap().to_lowercase().contains("excel"));
}
