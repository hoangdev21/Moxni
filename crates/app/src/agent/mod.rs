//! Cancelable, single-worker observe/act loop. COM references never cross threads.
use super::*;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
mod desktop;
mod driver;
mod excel;
mod plan;
mod pointer;
#[cfg(test)]
mod tests;
type Result<T> = std::result::Result<T, &'static str>;
pub const UPDATE: u32 = WM_APP + 9;
pub const ESC: i32 = 42;
const STOP: &str = "Đã dừng do người dùng can thiệp hoặc hết thời gian.";
static NEXT: AtomicUsize = AtomicUsize::new(1);

static TARGET: Mutex<Option<TargetWindow>> = Mutex::new(None);
static STATE: Mutex<Option<Session>> = Mutex::new(None);
#[derive(Clone, Copy)]
struct TargetWindow {
    handle: usize,
    pid: u32,
    thread: u32,
}
impl TargetWindow {
    fn hwnd(self) -> HWND {
        self.handle as HWND
    }
    fn valid(self) -> Result<()> {
        unsafe {
            let mut pid = 0;
            if GetWindowThreadProcessId(self.hwnd(), &mut pid) != self.thread
                || pid != self.pid
                || IsWindowVisible(self.hwnd()) == 0
                || IsIconic(self.hwnd()) != 0
            {
                return Err("Cửa sổ đích không còn khả dụng.");
            }
        }
        Ok(())
    }
    fn title(self) -> String {
        let mut buf = [0u16; 160];
        let n = unsafe { GetWindowTextW(self.hwnd(), buf.as_mut_ptr(), 160) };
        String::from_utf16_lossy(&buf[..n as usize])
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub fn remember(hwnd: HWND) {
    unsafe {
        let h = GetForegroundWindow();
        if h == hwnd {
            return;
        }
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(h, &mut pid);
        *TARGET.lock().unwrap() = (thread != 0
            && h != GetShellWindow()
            && pid != std::process::id())
        .then_some(TargetWindow {
            handle: h as usize,
            pid,
            thread,
        });
    }
}
pub fn command(line: &str) -> Option<&str> {
    let s = line.trim();
    let (mode, text) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    if mode.eq_ignore_ascii_case("agent") {
        return Some(text.trim());
    }
    let mut goal = s;
    for _ in 0..3 {
        let lower = goal.to_lowercase();
        let Some(prefix) = [
            "hãy ",
            "giúp tôi ",
            "vui lòng ",
            "tôi muốn ",
            "mình muốn ",
            "giúp mình ",
            "bạn hãy ",
        ]
        .into_iter()
        .find(|p| lower.starts_with(p)) else {
            break;
        };
        goal = goal
            .splitn(prefix.split_whitespace().count() + 1, ' ')
            .last()
            .unwrap_or("")
            .trim_start();
    }
    if goal.ends_with('?') {
        return None;
    }
    if goal.to_lowercase().starts_with("đánh dấu ") || goal.to_lowercase().starts_with("bỏ tích ")
    {
        return Some(goal);
    }
    let words = moxni_core::normalize(goal);
    if [
        "mo ",
        "open ",
        "tao ",
        "click ",
        "cuon ",
        "scroll ",
        "go ",
        "bam ",
        "dien ",
        "xoa ",
        "gui ",
        "ghi ",
        "thanh toan ",
        "chuyen ",
        "luu ",
        "nhan ",
        "hay ",
        "chay ",
        "tim kiem ",
        "khoi dong ",
        "chon ",
        "nhap ",
        "bat ",
        "tat ",
        "wait ",
        "cho ",
        "hotkey ",
        "press ",
        "excel ",
    ]
    .iter()
    .any(|p| words.starts_with(p))
        || words == "excel"
    {
        return Some(goal);
    }
    let verb = goal.split_whitespace().next()?.to_lowercase();
    matches!(
        verb.as_str(),
        "bấm"
            | "bam"
            | "nhấn"
            | "nhan"
            | "click"
            | "chọn"
            | "chon"
            | "nhập"
            | "nhap"
            | "điền"
            | "gõ"
            | "bật"
            | "tắt"
            | "tích"
            | "type"
            | "select"
            | "fill"
    )
    .then_some(goal)
}

struct Session {
    id: usize,
    hotkey: bool,
    result: Option<String>,
}
impl TargetWindow {
    fn current() -> Option<Self> {
        unsafe {
            let h = GetForegroundWindow();
            let mut pid = 0;
            let thread = GetWindowThreadProcessId(h, &mut pid);
            (thread != 0 && pid != std::process::id() && h != GetShellWindow()).then_some(Self {
                handle: h as usize,
                pid,
                thread,
            })
        }
    }
}
fn running(id: usize) -> bool {
    STATE.lock().unwrap().as_ref().is_some_and(|s| s.id == id)
}
pub fn active() -> bool {
    STATE.lock().unwrap().is_some()
}
pub fn executing() -> bool {
    active()
}
pub fn cancel(hwnd: HWND) {
    let prev = STATE.lock().unwrap().take();
    if let Some(s) = prev {
        ai::interrupt();
        if s.hotkey {
            unsafe {
                UnregisterHotKey(hwnd, ESC);
            }
        }
        let thread = CONFIRM.swap(0, Ordering::SeqCst);
        if thread != 0 {
            unsafe {
                EnumThreadWindows(thread as _, Some(close_prompt), 0);
            }
        }
    }
}
static CONFIRM: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn close_prompt(h: HWND, _: LPARAM) -> i32 {
    unsafe {
        let mut c = [0u16; 32];
        let n = GetClassNameW(h, c.as_mut_ptr(), 32);
        if String::from_utf16_lossy(&c[..n as usize]) == "#32770" {
            PostMessageW(h, WM_COMMAND, IDNO as usize, 0);
        }
    }
    1
}
fn confirm(prompt: &str) -> Result<()> {
    unsafe {
        CONFIRM.store(
            windows_sys::Win32::System::Threading::GetCurrentThreadId() as usize,
            Ordering::SeqCst,
        );
        let response = MessageBoxW(
            null_mut(),
            wide(prompt).as_ptr(),
            w!("Moxni • Xác nhận"),
            MB_YESNO | MB_DEFBUTTON2 | MB_TOPMOST | MB_ICONWARNING,
        );
        CONFIRM.store(0, Ordering::SeqCst);
        if response == IDYES { Ok(()) } else { Err(STOP) }
    }
}
fn show(hwnd: HWND, text: &str) {
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        island::expand(hwnd, true);
        view::animate(hwnd);
    }
    ai::display(hwnd, text);
}
pub fn interrupt(hwnd: HWND) {
    if active() {
        cancel(hwnd);
        show(hwnd, STOP)
    }
}
pub fn update(hwnd: HWND, id: usize) {
    let Some((key, text)) = ({
        let mut state = STATE.lock().unwrap();
        state
            .as_mut()
            .filter(|s| s.id == id)
            .and_then(|s| s.result.take().map(|r| (s.hotkey, r)))
            .inspect(|_| {
                state.take();
            })
    }) else {
        return;
    };
    if key {
        unsafe {
            UnregisterHotKey(hwnd, ESC);
        }
    }
    show(hwnd, &text);
}
pub fn start(hwnd: HWND, goal: &str) {
    if active() || ai::active() {
        return;
    }
    if goal.is_empty() {
        return ai::display(hwnd, "Bạn muốn Moxni làm gì?");
    }
    let own = !live::active();
    if own && unsafe { RegisterHotKey(hwnd, ESC, MOD_NOREPEAT, VK_ESCAPE as _) } == 0 {
        return ai::display(hwnd, "Không giữ được phím Esc.");
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let generation = ai::generation();
    let target = *TARGET.lock().unwrap();
    *STATE.lock().unwrap() = Some(Session {
        id,
        hotkey: own,
        result: None,
    });
    let handle = hwnd as usize;
    let goal = goal.to_owned();
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
        if let Some(t) = target
            && t.valid().is_ok()
        {
            SetForegroundWindow(t.hwnd());
        }
    }
    if std::thread::Builder::new()
        .spawn(move || {
            let result = unsafe {
                if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _) < 0 {
                    Err("Không mở được COM.")
                } else {
                    let result = work(id, generation, target, &goal);
                    CoUninitialize();
                    result
                }
            };
            let mut state = STATE.lock().unwrap();
            if let Some(session) = state.as_mut().filter(|s| s.id == id) {
                session.result = Some(result.unwrap_or_else(str::to_owned));
                unsafe {
                    PostMessageW(handle as HWND, UPDATE, id, 0);
                }
            }
        })
        .is_err()
    {
        cancel(hwnd);
        show(hwnd, "Không tạo được luồng Agent.")
    }
}
fn work(id: usize, generation: usize, target: Option<TargetWindow>, goal: &str) -> Result<String> {
    let check = || {
        if running(id) && ai::current(generation) {
            Ok(())
        } else {
            Err(STOP)
        }
    };
    let words = moxni_core::normalize(goal);
    if words
        .split(|c: char| !c.is_alphanumeric())
        .any(|s| s == "excel")
        || words.starts_with("tao bang ")
    {
        let mut host = driver::Spreadsheet::new(goal, check);
        return driver::run(goal, generation, &mut host, check);
    }
    if goal == "list" {
        let d = desktop::Desktop::open(target.ok_or("Hãy chọn cửa sổ trước.")?)?;
        let mut out = format!("{} • PID {}", target.unwrap().title(), target.unwrap().pid);
        for c in &d.items {
            out.push_str(&format!("\n{:?}   {}", c.kind, c.label))
        }
        return Ok(out);
    }
    let mut host = plan::WindowsHost::new(id, goal, target);
    driver::run(goal, generation, &mut host, check)
}
