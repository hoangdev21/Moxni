use super::*;
use capture::{Area, cursor, monitor};
use overlay::Overlay;
use std::{
    cell::RefCell,
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant},
};
use windows::Win32::{System::Com::CoCreateInstance as create, UI::Accessibility::*};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Hit {
    area: Area,
    label: String,
    private: bool,
    pid: i32,
}

struct Reader(IUIAutomation, IUIAutomationCacheRequest);
impl Reader {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            let ui: IUIAutomation = create(
                &CUIAutomation,
                None,
                windows::Win32::System::Com::CLSCTX_INPROC_SERVER,
            )?;
            let cache = ui.CreateCacheRequest()?;
            for id in [
                UIA_BoundingRectanglePropertyId,
                UIA_NamePropertyId,
                UIA_LocalizedControlTypePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_ProcessIdPropertyId,
            ] {
                cache.AddProperty(id)?;
            }
            Ok(Self(ui, cache))
        }
    }
    fn hit(&self, p: POINT) -> Option<Hit> {
        unsafe {
            let pt = windows::Win32::Foundation::POINT { x: p.x, y: p.y };
            let e = self.0.ElementFromPointBuildCache(pt, &self.1).ok()?;
            let r = e.CachedBoundingRectangle().ok()?;
            let area = Area(r.left, r.top, r.right, r.bottom).intersection(monitor(p)?)?;
            if !area.contains(p) {
                return None;
            }
            let private = e.CachedIsPassword().map_or(true, |v| v.as_bool());
            let pid = e.CachedProcessId().ok()?;
            if !cfg!(test) && pid == std::process::id() as i32 {
                return None;
            }
            let label = if private {
                "Vùng bảo mật".to_string()
            } else {
                let kind = e.CachedLocalizedControlType().unwrap_or_default();
                let name = e.CachedName().unwrap_or_default();
                format!("{kind}  {name}")
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(90)
                    .collect()
            };
            Some(Hit {
                area,
                label,
                private,
                pid,
            })
        }
    }
}

struct Session {
    can_explain: bool,
    explain: bool,
    overlay: Overlay,
    send: SyncSender<POINT>,
    recv: Receiver<Option<Hit>>,
    seen: Option<Hit>,
    busy: bool,
    verify: bool,
    pending: Option<(i32, i32)>,
    point: Option<(i32, i32)>,
    last: Instant,
    started: Instant,
}
thread_local! {static ACTIVE:RefCell<Option<Session>>=const{RefCell::new(None)};}
pub const TIMER: usize = 20;
pub const CANCEL: usize = 21;
pub const COPY: usize = 22;
pub const EXPLAIN: usize = 23;

pub fn active() -> bool {
    ACTIVE.with(|a| a.try_borrow().is_ok_and(|s| s.is_some()))
}
pub fn stop(hwnd: HWND) {
    if let Some(s) = ACTIVE.take() {
        unsafe {
            KillTimer(hwnd, TIMER);
            UnregisterHotKey(hwnd, CANCEL as i32);
            UnregisterHotKey(hwnd, COPY as i32);
            if s.can_explain {
                UnregisterHotKey(hwnd, EXPLAIN as i32);
            }
        }
        drop(s);
    }
}

pub fn start(hwnd: HWND) {
    stop(hwnd);
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
    let Some(overlay) = Overlay::new() else {
        return error("Không tạo được khung đánh dấu.");
    };
    let (send, requests) = mpsc::sync_channel(1);
    let (results, recv) = mpsc::sync_channel(1);
    // Only one request in flight. Closing the session drops both endpoints.
    if std::thread::Builder::new()
        .spawn(move || unsafe {
            if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) < 0 {
                return;
            }
            if let Ok(reader) = Reader::new() {
                while let Ok(p) = requests.recv() {
                    if results.send(reader.hit(p)).is_err() {
                        break;
                    }
                }
            }
            CoUninitialize();
        })
        .is_err()
    {
        return error("Không khởi động được UI Automation.");
    }
    let now = Instant::now();
    ACTIVE.set(Some(Session {
        can_explain: unsafe {
            RegisterHotKey(hwnd, EXPLAIN as i32, MOD_NOREPEAT, VK_F7 as u32) != 0
        },
        explain: false,
        overlay,
        send,
        recv,
        seen: None,
        busy: false,
        verify: false,
        pending: None,
        point: None,
        last: now,
        started: now,
    }));
    unsafe {
        if RegisterHotKey(hwnd, CANCEL as i32, MOD_NOREPEAT, VK_ESCAPE as u32) == 0
            || RegisterHotKey(hwnd, COPY as i32, MOD_NOREPEAT, VK_F8 as u32) == 0
            || SetTimer(hwnd, TIMER, 50, None) == 0
        {
            stop(hwnd);
            return error("Không thể bắt đầu. Kiểm tra phím Esc và F8 có đang được dùng không.");
        }
    }
    tick(hwnd, false);
}

enum Step {
    Continue,
    End,
    Unavailable,
    Copy(Area),
    Explain(Area, String),
    Changed,
}

impl Session {
    fn update(&mut self, copy: bool, p: POINT) -> Step {
        if self.started.elapsed() > Duration::from_secs(60) {
            return Step::End;
        }
        let Some(screen) = monitor(p) else {
            return Step::End;
        };
        let pos = (p.x, p.y);
        if copy && self.pending.is_none() {
            if self
                .seen
                .as_ref()
                .is_none_or(|h| h.private || !h.area.contains(p))
            {
                return Step::Changed;
            }
            self.pending = Some(pos);
        }
        if self.pending.is_some_and(|v| v != pos) {
            return Step::Changed;
        }
        if self.busy {
            match self.recv.try_recv() {
                Ok(hit) => {
                    self.busy = false;
                    let hit = hit.filter(|h| h.area.contains(p));
                    if self.verify {
                        return match hit {
                            Some(h) if !h.private && Some(&h) == self.seen.as_ref() => {
                                if self.explain {
                                    Step::Explain(h.area, h.label)
                                } else {
                                    Step::Copy(h.area)
                                }
                            }
                            _ => Step::Changed,
                        };
                    }
                    if self.pending.is_none() && self.point == Some(pos) {
                        self.seen = hit;
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => return Step::Unavailable,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.verify {
            return Step::Continue;
        }
        if let Some(h) = &self.seen
            && !h.area.contains(p)
        {
            self.seen = None;
        }
        if !self.busy
            && (self.pending.is_some()
                || self.point != Some(pos)
                || self.last.elapsed() >= Duration::from_millis(250))
        {
            self.verify = self.pending.is_some();
            self.point = Some(pos);
            if self.send.try_send(p).is_err() {
                return Step::Unavailable;
            }
            self.busy = true;
            self.last = Instant::now();
        }
        let (area, title) = match &self.seen {
            Some(h) => {
                let a = h.area;
                let hint = if h.private {
                    "Esc thoát"
                } else if self.can_explain {
                    "F7 hỏi AI   F8 chụp   Esc thoát"
                } else {
                    "F8 chụp   Esc thoát"
                };
                (
                    Some(a),
                    format!("{hint}    {} × {}    {}", a.width(), a.height(), h.label),
                )
            }
            None => (
                None,
                "Esc thoát    •    Trỏ vào một phần tử để kiểm tra…".into(),
            ),
        };
        self.overlay.show(area, title, screen, p);
        Step::Continue
    }
}

pub fn explain(hwnd: HWND) {
    let ready = ACTIVE.with_borrow_mut(|value| {
        if let Some(session) = value
            && session.can_explain
            && session.pending.is_none()
        {
            session.explain = true;
            true
        } else {
            false
        }
    });
    if ready {
        tick(hwnd, true)
    }
}

pub fn tick(hwnd: HWND, copy: bool) {
    let Some(mut s) = ACTIVE.take() else { return };
    let action = cursor().map_or(Step::End, |p| s.update(copy, p));
    ACTIVE.set(Some(s));
    if matches!(action, Step::Continue) {
        return;
    }
    stop(hwnd);
    match action {
        Step::Copy(a) => capture::copy(hwnd, a),
        Step::Explain(a, label) => ai::explain(hwnd, a, &label),
        Step::Changed => error("Vùng đã thay đổi, chưa sẵn sàng hoặc được bảo vệ. Không chụp ảnh."),
        Step::Unavailable => error("Không kết nối được với UI Automation."),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires interactive desktop"]
    fn fixture_inspect_and_verify() {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let p = POINT { x: 180, y: 200 };
            let button = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("BUTTON"),
                w!("MoxniFixture"),
                WS_POPUP | WS_VISIBLE,
                60,
                155,
                240,
                90,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!button.is_null());
            UpdateWindow(button);
            let expected = Area(60, 155, 300, 245);
            let mut overlay = Overlay::new().unwrap();
            let (send, requests) = mpsc::sync_channel(1);
            let (results, recv) = mpsc::sync_channel(1);
            let task = std::thread::spawn(move || {
                assert!(CoInitializeEx(null(), COINIT_MULTITHREADED as u32) >= 0);
                {
                    let reader = Reader::new().unwrap();
                    while let Ok(pt) = requests.recv() {
                        if results.send(reader.hit(pt)).is_err() {
                            break;
                        }
                    }
                }
                CoUninitialize();
            });
            overlay.show(None, "Loading".into(), monitor(p).unwrap(), p);
            let now = Instant::now();
            let mut s = Session {
                can_explain: true,
                explain: false,
                overlay,
                send,
                recv,
                seen: None,
                busy: false,
                verify: false,
                pending: None,
                point: None,
                last: now,
                started: now,
            };
            let mut pressed = false;
            let mut copied = false;
            while now.elapsed() < Duration::from_secs(6) {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let press = !pressed && s.seen.is_some();
                if press {
                    let hit = s.seen.as_ref().unwrap();
                    assert!(hit.label.contains("MoxniFixture") && !hit.private);
                    assert_eq!(hit.area, expected);
                    let frame = FindWindowW(w!("Moxni.Highlight"), w!(""));
                    let mut r = RECT::default();
                    assert_ne!(GetWindowRect(frame, &mut r), 0);
                    assert_eq!(Area(r.left, r.top, r.right, r.bottom), expected);
                    assert_eq!(WindowFromPoint(p), button);
                    pressed = true;
                }
                match s.update(press, p) {
                    Step::Continue => {}
                    Step::Copy(a) => {
                        assert_eq!(a, expected);
                        copied = true;
                        break;
                    }
                    _ => panic!("fixture verification failed"),
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(copied);
            assert!(matches!(
                s.update(false, POINT { x: 181, y: 200 }),
                Step::Changed
            ));
            s.pending = None;
            s.verify = false;
            s.seen.as_mut().unwrap().private = true;
            assert!(matches!(s.update(true, p), Step::Changed));
            s.seen.as_mut().unwrap().private = false;
            SetWindowTextW(button, w!("Changed"));
            assert!(matches!(s.update(true, p), Step::Continue));
            let limit = Instant::now() + Duration::from_secs(4);
            loop {
                assert!(Instant::now() < limit);
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                match s.update(false, p) {
                    Step::Changed => break,
                    Step::Continue => std::thread::sleep(Duration::from_millis(10)),
                    _ => panic!("Changed control must not be captured"),
                }
            }
            drop(s);
            DestroyWindow(button);
            task.join().unwrap();
        }
    }
}
