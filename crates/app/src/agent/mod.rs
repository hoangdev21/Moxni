//! A single UIA worker holds the original COM elements until execution ends.
//! Only the UI thread may approve a preview. Queued messages carry a generation.
use super::*;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Sender},
    },
    time::{Duration, Instant},
};
mod desktop;
mod plan;
type Result<T> = std::result::Result<T, &'static str>;
pub const UPDATE: u32 = WM_APP + 9;
pub const ESC: i32 = 42;
const STOP: &str = "Đã dừng do người dùng can thiệp hoặc hết thời gian.";
static NEXT: AtomicUsize = AtomicUsize::new(1);
static VERIFIED: AtomicUsize = AtomicUsize::new(0);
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

#[derive(PartialEq, Eq, Clone, Copy)]
enum Phase {
    Planning,
    Queued,
    Preview,
    Executing,
    Finished,
}
struct Session {
    id: usize,
    target: TargetWindow,
    approve: Sender<()>,
    phase: Phase,
    text: String,
    hotkey: bool,
    model: bool,
}
fn running(id: usize) -> bool {
    STATE.lock().unwrap().as_ref().is_some_and(|s| s.id == id)
}
pub fn active() -> bool {
    STATE.lock().unwrap().is_some()
}
pub fn executing() -> bool {
    STATE
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|s| s.phase == Phase::Executing)
}
pub fn ready() -> bool {
    STATE
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|s| s.phase == Phase::Preview)
}
pub fn cancel(hwnd: HWND) {
    let session = STATE.lock().unwrap().take();
    if let Some(s) = session {
        if s.hotkey {
            unsafe {
                UnregisterHotKey(hwnd, ESC);
            }
        }
        if s.model && s.phase == Phase::Planning {
            ai::cancel();
        }
    }
}
pub fn interrupt(hwnd: HWND) {
    if active() {
        cancel(hwnd);
        ai::display(
            hwnd,
            "Đã dừng Agent. Những thao tác đã thực hiện vẫn được giữ.",
        );
    }
}

fn post(handle: usize, id: usize, phase: Phase, text: String) {
    let mut state = STATE.lock().unwrap();
    if let Some(s) = state.as_mut()
        && s.id == id
    {
        s.phase = phase;
        s.text = text;
        unsafe {
            PostMessageW(handle as HWND, UPDATE, id, 0);
        }
    }
}

pub fn update(hwnd: HWND, id: usize) {
    let (done, hotkey, text) = {
        let mut state = STATE.lock().unwrap();
        let Some(s) = state.as_mut().filter(|s| s.id == id) else {
            return;
        };
        if s.phase == Phase::Queued {
            s.phase = Phase::Preview;
        }
        let value = (s.phase == Phase::Finished, s.hotkey, s.text.clone());
        if value.0 {
            state.take();
        }
        value
    };
    if done && hotkey {
        unsafe {
            UnregisterHotKey(hwnd, ESC);
        }
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            reveal(hwnd);
        }
    }
    if live::active() {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                view::animate(hwnd);
            }
        }
        island::expand(hwnd, true);
    }
    ai::display(hwnd, &text);
}

pub fn start(hwnd: HWND, goal: &str) {
    if active() || ai::active() {
        return;
    }
    if goal.is_empty() {
        return ai::display(
            hwnd,
            "Gọi Moxni từ cửa sổ cần thao tác.\nagent list  •  xem các nhãn\nagent nhập \"An\" vào \"Tên\" rồi bật \"Ghi nhớ\"\nEnter lập kế hoạch. Ctrl + Enter chạy.",
        );
    }
    let Some(target) = *TARGET.lock().unwrap() else {
        return ai::display(hwnd, "Hãy mở ứng dụng đích rồi gọi Moxni bằng phím tắt.");
    };
    if !live::permits(target.hwnd()) {
        return ai::display(
            hwnd,
            "Hãy chọn cửa sổ trên màn hình Live rồi thử lại khi có ảnh mới.",
        );
    }
    let (approve, wait) = mpsc::channel();
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    VERIFIED.store(0, Ordering::Release);
    let handle = hwnd as usize;
    let goal = goal.to_string();
    *STATE.lock().unwrap() = Some(Session {
        id,
        target,
        approve,
        phase: Phase::Planning,
        text: String::new(),
        hotkey: false,
        model: false,
    });
    ai::display(hwnd, "Đang đọc giao diện và lập kế hoạch…  Esc để hủy.");
    if std::thread::Builder::new()
        .spawn(move || {
            let result = unsafe {
                if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) < 0 {
                    Err("Không khởi động được UI Automation.")
                } else {
                    let value = work(handle, id, target, &goal, wait);
                    CoUninitialize();
                    value
                }
            };
            let text = result.unwrap_or_else(|reason| {
                format!(
                    "{} bước đã xác minh. {reason}",
                    VERIFIED.load(Ordering::Acquire)
                )
            });
            post(handle, id, Phase::Finished, text);
        })
        .is_err()
    {
        cancel(hwnd);
        ai::display(hwnd, "Không tạo được luồng Agent.");
    }
}

fn work(
    handle: usize,
    id: usize,
    target: TargetWindow,
    goal: &str,
    wait: mpsc::Receiver<()>,
) -> Result<String> {
    let desk = desktop::Desktop::open(target)?;
    let title = target.title();
    let mut summary = format!("{title}  •  PID {}", target.pid);
    if goal.eq_ignore_ascii_case("list") {
        for c in &desk.items {
            let kind = match c.kind {
                plan::Kind::Field => "Nhập",
                plan::Kind::Toggle => "Bật/tắt",
                plan::Kind::Choice => "Chọn",
                plan::Kind::Button => "Nút",
            };
            summary.push_str(&format!("\n{kind}   {:?}", c.label));
        }
        return Ok(summary);
    }
    if !running(id) {
        return Err(STOP);
    }
    let generation = ai::generation();
    let steps = plan::build(generation, goal, &desk.items, || {
        let mut state = STATE.lock().unwrap();
        let s = state.as_mut().filter(|s| s.id == id).ok_or(STOP)?;
        s.model = true;
        Ok(())
    })?;
    summary.push_str(&format!(
        "\nYêu cầu  {}\nCtrl + Enter để chạy • Esc để hủy",
        goal
    ));
    summary.push_str(&plan::describe(&desk.items, &steps));
    post(handle, id, Phase::Queued, summary);
    wait.recv_timeout(Duration::from_secs(90))
        .map_err(|_| "Bản xem trước đã hết hạn.")?;
    if target.title() != title {
        return Err("Tiêu đề cửa sổ đã đổi. Hãy lập lại kế hoạch.");
    }
    let count = desk.run(&steps, id)?;
    let report = if steps
        .iter()
        .any(|s| matches!(s.action, plan::Action::Click(_)))
    {
        format!(
            "Đã thực hiện {count} bước. Giao diện đã thay đổi sau khi bấm. Hãy kiểm tra kết quả cuối."
        )
    } else {
        format!("Đã xác minh {count}/{count} bước.")
    };
    Ok(format!("{report}{}", plan::describe(&desk.items, &steps)))
}

pub fn approve(hwnd: HWND) {
    if !ready() || unsafe { GetForegroundWindow() } != hwnd {
        return;
    }
    let own_key = !live::active();
    if own_key && unsafe { RegisterHotKey(hwnd, ESC, MOD_NOREPEAT, VK_ESCAPE as u32) } == 0 {
        cancel(hwnd);
        return ai::display(hwnd, "Không giữ được phím Esc. Đã hủy kế hoạch.");
    }
    let (target, tx) = {
        let mut state = STATE.lock().unwrap();
        let Some(s) = state.as_mut().filter(|s| s.phase == Phase::Preview) else {
            unsafe {
                UnregisterHotKey(hwnd, ESC);
            }
            return;
        };
        s.phase = Phase::Executing;
        s.hotkey = own_key;
        (s.target, s.approve.clone())
    };
    if target.valid().is_err() || !live::permits(target.hwnd()) {
        cancel(hwnd);
        return ai::display(hwnd, "Cửa sổ đích đã đổi.");
    }
    ai::display(hwnd, "Đang chạy. Nhấn Esc để dừng.");
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
        SetForegroundWindow(target.hwnd());
    }
    let _ = tx.send(());
}

#[cfg(test)]
mod tests;
