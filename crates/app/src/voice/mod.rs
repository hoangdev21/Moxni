//! Short, explicitly started voice sessions. All audio stays in memory.
use super::*;
use moxni_core::voice::{Intent, route};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

pub(crate) mod audio;
type Result<T> = std::result::Result<T, &'static str>;
const SETUP: &str = "Thiếu Whisper. Chạy scripts/setup-voice.ps1 bằng PowerShell 7.";
const CANCEL: &str = "Đã hủy.";
const FAILED: &str = "Whisper không nhận diện được âm thanh. Nhấn F6 để thử lại.";
pub const HOTKEY: i32 = 51;
pub const DONE: u32 = WM_APP + 11;
pub const DECODING: u32 = WM_APP + 12;
pub static SHORTCUT: OnceLock<&'static str> = OnceLock::new();
static NEXT: AtomicUsize = AtomicUsize::new(1);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static STOP: AtomicUsize = AtomicUsize::new(0);
static ANSWER: Mutex<Option<(usize, Result<Transcript>)>> = Mutex::new(None);

#[derive(Debug)]
struct Transcript {
    text: String,
    confident: bool,
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Acquire) != 0
}
fn current(id: usize) -> bool {
    ACTIVE.load(Ordering::Acquire) == id
}
pub fn decoding() -> bool {
    active() && current(STOP.load(Ordering::Acquire))
}
pub fn cancel(hwnd: HWND) {
    if ACTIVE.swap(0, Ordering::AcqRel) != 0 {
        ANSWER.lock().unwrap().take();
        unsafe {
            InvalidateRect(GetDlgItem(hwnd, EDIT_ID), null(), 1);
            InvalidateRect(hwnd, null(), 0);
        }
    }
}
pub(crate) fn root() -> Result<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(SETUP)?).join("Moxni/voice");
    if !dir.join("whisper-cli.exe").is_file() || !dir.join("small.bin").is_file() {
        return Err(SETUP);
    }
    Ok(dir)
}

fn parse(bytes: &[u8]) -> Result<Transcript> {
    let decoded: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(bytes)).map_err(|_| FAILED)?;
    let segments = decoded["transcription"].as_array().ok_or(FAILED)?;
    let mut text = String::new();
    let (mut count, mut sum, mut low) = (0, 0., 1.0_f64);
    for s in segments {
        text.push_str(s["text"].as_str().ok_or(FAILED)?);
        text.push(' ');
        for token in s["tokens"].as_array().ok_or(FAILED)? {
            if token["id"].as_u64().unwrap_or(u64::MAX) >= 50257 {
                continue;
            }
            let probability = token["p"].as_f64().unwrap_or_default();
            sum += probability;
            low = low.min(probability);
            count += 1;
        }
    }
    let text = text.trim().to_owned();
    if text.is_empty()
        || text.contains('\u{fffd}')
        || text.encode_utf16().count() > 950
        || count == 0
    {
        return Err(FAILED);
    }
    // Token probabilities are a guard, not a calibrated word error estimate.
    Ok(Transcript {
        text,
        confident: low >= 0.25 && sum / count as f64 >= 0.68,
    })
}

fn transcribe(id: usize, dir: &Path, wav: Vec<u8>) -> Result<Transcript> {
    decode(dir, wav, || current(id))
}
pub(crate) fn live_text(wav: Vec<u8>, valid: impl Fn() -> bool) -> Result<(String, bool)> {
    let t = decode(&root()?, wav, valid)?;
    Ok((t.text, t.confident))
}
fn decode(dir: &Path, wav: Vec<u8>, valid: impl Fn() -> bool) -> Result<Transcript> {
    if !valid() {
        return Err(CANCEL);
    }
    let ctx = ((wav.len() / 640 + 128).next_multiple_of(64)).clamp(384, 1024);
    let mut child = Command::new(dir.join("whisper-cli.exe"))
        .current_dir(dir)
        .creation_flags(0x08000000)
        .args([
            "-m",
            "small.bin",
            "-l",
            "vi",
            "-ng",
            "-np",
            "-nt",
            "-nf",
            "-bs",
            "1",
            "-bo",
            "1",
            "-t",
            "6",
            "-ac",
            &ctx.to_string(),
            "-f",
            "-",
            "-ojf",
            "-of",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| SETUP)?;
    let result = (|| {
        let mut input = child.stdin.take().ok_or(FAILED)?;
        let output = child.stdout.take().ok_or(FAILED)?;
        let io = std::thread::Builder::new()
            .spawn(move || {
                input.write_all(&wav)?;
                drop(input);
                let mut bytes = Vec::new();
                output.take(512 * 1024).read_to_end(&mut bytes)?;
                Ok::<_, std::io::Error>(bytes)
            })
            .map_err(|_| FAILED)?;
        let start = Instant::now();
        loop {
            if !valid() {
                return Err(CANCEL);
            }
            if let Some(status) = child.try_wait().map_err(|_| FAILED)? {
                if !status.success() {
                    return Err(FAILED);
                }
                break;
            }
            if start.elapsed() > Duration::from_secs(30) {
                return Err(FAILED);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        parse(&io.join().map_err(|_| FAILED)?.map_err(|_| FAILED)?)
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

pub fn toggle(hwnd: HWND) {
    let previous = ACTIVE.load(Ordering::Acquire);
    if previous != 0 {
        STOP.store(previous, Ordering::Release);
        unsafe {
            InvalidateRect(hwnd, null(), 0);
        }
        return;
    }
    if agent::active() || ai::active() {
        return;
    }
    let dir = match root() {
        Ok(v) => v,
        Err(e) => return error(e),
    };
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            reveal(hwnd);
        }
        if GetForegroundWindow() != hwnd {
            return;
        }
        SetFocus(GetDlgItem(hwnd, EDIT_ID));
    }
    ai::clear(hwnd);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let handle = hwnd as usize;
    ACTIVE.store(id, Ordering::Release);
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
    if std::thread::Builder::new()
        .spawn(move || {
            let result = audio::record(id).and_then(|wav| {
                if !current(id) {
                    return Err(CANCEL);
                }
                STOP.store(id, Ordering::Release);
                unsafe {
                    PostMessageW(handle as HWND, DECODING, id, 0);
                }
                transcribe(id, &dir, wav)
            });
            let mut slot = ANSWER.lock().unwrap();
            if current(id) {
                *slot = Some((id, result));
                unsafe {
                    PostMessageW(handle as HWND, DONE, id, 0);
                }
            }
        })
        .is_err()
    {
        cancel(hwnd);
        error("Không tạo được luồng giọng nói.")
    }
}

fn take_result(id: usize) -> Option<Result<Transcript>> {
    if id == 0 || !current(id) {
        return None;
    }
    let mut slot = ANSWER.lock().unwrap();
    slot.take_if(|(token, _)| *token == id).map(|(_, v)| v)
}

pub fn finish(hwnd: HWND, id: usize) {
    let Some(result) = take_result(id) else {
        return;
    };
    cancel(hwnd);
    if unsafe { GetForegroundWindow() != hwnd || IsWindowVisible(hwnd) == 0 } {
        return;
    }
    let transcript = match result {
        Ok(t) => t,
        Err(e) => return error(e),
    };
    let (command, run) = match route(&transcript.text) {
        Intent::Open(title) => (title.to_string(), true),
        Intent::Ask(q) => (format!("ai {q}"), true),
        Intent::Plan(plan) => (plan, true),
        Intent::Review(line) => (line, false),
    };
    unsafe {
        let edit = GetDlgItem(hwnd, EDIT_ID);
        SetWindowTextW(edit, wide(&command).as_ptr());
        SendMessageW(
            edit,
            windows_sys::Win32::UI::Controls::EM_SETSEL,
            usize::MAX,
            -1,
        );
    }
    if run && transcript.confident && input(hwnd) == command {
        execute(hwnd, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_messages_cannot_consume_new_input() {
        ACTIVE.store(87, Ordering::Release);
        *ANSWER.lock().unwrap() = Some((87, Err(CANCEL)));
        assert!(take_result(86).is_none());
        assert!(matches!(take_result(87), Some(Err(CANCEL))));
        ACTIVE.store(0, Ordering::Release);
        assert!(take_result(87).is_none());
        assert!(matches!(
            transcribe(87, Path::new("."), vec![]),
            Err(CANCEL)
        ));
    }
    #[test]
    fn reject_empty_and_low_confidence() {
        assert!(parse(br#"{"transcription":[]}"#).is_err());
        let data = br#"{"transcription":[{"text":"abc","tokens":[{"id":2,"p":0.1}]}]}"#;
        assert!(!parse(data).unwrap().confident);
    }
    #[test]
    #[ignore = "requires Whisper and local 16 kHz mono PCM WAV fixture directory MOXNI_VOICE_TEST"]
    fn vietnamese() {
        let dir = root().unwrap();
        let path = PathBuf::from(std::env::var_os("MOXNI_VOICE_TEST").unwrap());
        let mut hits = 0;
        for i in 0..8 {
            let data = std::fs::read(path.join(format!("cmd{i}.wav"))).unwrap();
            let pcm = data[44..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| i16::from_le_bytes([s[0], s[1]]))
                .collect::<Vec<_>>();
            let start = Instant::now();
            let text = transcribe(0, &dir, audio::fixture(&pcm).unwrap()).unwrap();
            let intent = route(&text.text);
            println!("{i} {:?} {text:?} {intent:?}", start.elapsed());
            let correct = match i {
                0 => intent == Intent::Open("Máy tính"),
                1 => intent == Intent::Open("Ghi chú"),
                2 => intent == Intent::Open("Âm thanh"),
                3 => matches!(intent, Intent::Ask(_)),
                4 => matches!(intent,Intent::Plan(ref x) if x.contains("Việt Nam")),
                5 => matches!(intent,Intent::Review(ref x) if x.starts_with("vision ")),
                6 => matches!(intent,Intent::Plan(ref x) if x.contains("ghi nhớ")),
                _ => intent == Intent::Open("Cài đặt"),
            };
            if correct {
                hits += 1
            }
            if matches!(intent, Intent::Open(_)) {
                assert!(correct)
            }
        }
        println!("{hits}/8 expected routes");
        assert!(hits >= 6);
    }
}
