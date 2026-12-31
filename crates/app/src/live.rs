//! A visible session owns one screen sample, a short text history and an
//! optional microphone. No audio or frames are queued behind model inference.
use super::*;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};
use voice::audio::Speech;

pub const ESC: i32 = 71;
pub const EVENT: u32 = WM_APP + 17;
const LIMIT: Duration = Duration::from_secs(600);
static SESSION: Mutex<Option<Arc<Session>>> = Mutex::new(None);
static NEXT: AtomicUsize = AtomicUsize::new(1);

struct Frame {
    time: Instant,
    bytes: Vec<u8>,
}
enum Event {
    Started,
    Decoding,
    Question(String, Vec<u8>),
    Note(String),
    Failed(&'static str),
}
#[derive(Default)]
struct Dialog {
    history: VecDeque<(String, String)>,
    last: String,
    status: &'static str,
}
impl Dialog {
    fn remember(&mut self, answer: &str) {
        if self.last.is_empty() {
            return;
        }
        if self.history.len() == 2 {
            self.history.pop_front();
        }
        self.history.push_back((
            self.last.chars().take(180).collect(),
            answer.chars().take(340).collect(),
        ))
    }
}
struct Session {
    area: capture::Area,
    id: usize,
    hwnd: usize,
    since: Instant,
    alive: AtomicBool,
    mic: AtomicBool,
    epoch: AtomicUsize,
    turn: AtomicUsize,
    level: AtomicUsize,
    frame: Mutex<Option<Frame>>,
    dialog: Mutex<Dialog>,
    events: Mutex<VecDeque<(usize, Event)>>,
}
fn session() -> Option<Arc<Session>> {
    SESSION.lock().unwrap().clone()
}
pub fn sample() -> Result<Option<Vec<u8>>, &'static str> {
    session()
        .map(|s| s.sample().ok_or("Chưa có ảnh mới. Hãy thử lại."))
        .transpose()
}
pub fn permits(hwnd: HWND) -> bool {
    let Some(s) = session() else { return true };
    let mut r = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
        return false;
    }
    let pt = POINT {
        x: r.left.midpoint(r.right),
        y: r.top.midpoint(r.bottom),
    };
    s.valid()
        && s.area.contains(pt)
        && s.frame
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|f| f.time.elapsed() < Duration::from_millis(950))
}
pub fn active() -> bool {
    SESSION.lock().unwrap().is_some()
}
pub fn setup(line: &str) -> bool {
    line.trim().eq_ignore_ascii_case("live")
}
pub struct Info {
    pub seconds: u64,
    pub mic: bool,
    pub level: usize,
    pub last: String,
    pub status: &'static str,
    pub fresh: bool,
}
pub fn info() -> Option<Info> {
    let s = session()?;
    let d = s.dialog.lock().unwrap();
    let fresh = s
        .frame
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|f| f.time.elapsed() < Duration::from_millis(950));
    Some(Info {
        seconds: s.since.elapsed().as_secs(),
        mic: s.mic.load(SeqCst),
        level: s.level.load(SeqCst),
        last: d.last.clone(),
        status: d.status,
        fresh,
    })
}

impl Session {
    fn valid(&self) -> bool {
        self.alive.load(SeqCst) && self.since.elapsed() < LIMIT
    }
    fn post(&self, turn: usize, event: Event) {
        if !self.alive.load(SeqCst) {
            return;
        }
        let mut queue = self.events.lock().unwrap();
        if queue.len() >= 12 {
            queue.pop_front();
        }
        queue.push_back((turn, event));
        unsafe {
            PostMessageW(self.hwnd as HWND, EVENT, self.id, 0);
        }
    }
    fn sample(&self) -> Option<Vec<u8>> {
        if !self.valid() {
            return None;
        }
        self.frame
            .lock()
            .unwrap()
            .as_ref()
            .filter(|f| f.time.elapsed() < Duration::from_millis(950))
            .map(|f| f.bytes.clone())
    }
    fn watch(self: Arc<Self>, area: capture::Area) {
        while self.valid() {
            if capture::monitor(POINT {
                x: area.0,
                y: area.1,
            }) != Some(area)
            {
                break;
            }
            let Some(bytes) = vision::snapshot(area) else {
                break;
            };
            if !self.valid() {
                break;
            }
            {
                let mut slot = self.frame.lock().unwrap();
                *slot = Some(Frame {
                    bytes,
                    time: Instant::now(),
                });
            }
            std::thread::sleep(Duration::from_millis(if self.turn.load(SeqCst) > 0 {
                180
            } else {
                320
            }));
        }
        if self.alive.load(SeqCst) {
            self.post(
                0,
                Event::Failed(if self.since.elapsed() >= LIMIT {
                    "Phiên Live đã hết 10 phút."
                } else {
                    "Không đọc được màn hình đã chọn. Phiên Live đã dừng."
                }),
            );
        }
    }
    fn listen(self: Arc<Self>, epoch: usize) {
        let valid = || self.valid() && self.epoch.load(SeqCst) == epoch && self.mic.load(SeqCst);
        let mut turn = 0;
        let result = voice::audio::stream(
            valid,
            |n| self.level.store(n, SeqCst),
            |event| {
                if !valid() {
                    return;
                }
                match event {
                    Speech::Start => {
                        turn = self.turn.fetch_add(1, SeqCst) + 1;
                        self.post(turn, Event::Started)
                    }
                    Speech::TooLong => self.post(
                        turn,
                        Event::Note("Câu quá dài. Hãy nói lại ngắn hơn.".into()),
                    ),
                    Speech::End(wav) => {
                        let n = turn;
                        if self.turn.load(SeqCst) != n {
                            return;
                        }
                        let Some(image) = self.sample() else {
                            self.post(n, Event::Note("Chưa có ảnh mới. Hãy hỏi lại.".into()));
                            return;
                        };
                        self.post(n, Event::Decoding);
                        let s = self.clone();
                        if std::thread::Builder::new()
                            .spawn(move || {
                                let valid = || {
                                    s.valid()
                                        && s.epoch.load(SeqCst) == epoch
                                        && s.turn.load(SeqCst) == n
                                };
                                let result = voice::live_text(wav, valid);
                                if !valid() {
                                    return;
                                }
                                let event = match result {
                                    Ok((q, true)) => Event::Question(q, image),
                                    Ok((q, false)) => Event::Note(format!(
                                        "Chưa nghe rõ “{q}”. Hãy nói lại hoặc gõ câu hỏi."
                                    )),
                                    Err(e) => Event::Note(e.into()),
                                };
                                s.post(n, event);
                            })
                            .is_err()
                        {
                            self.post(n, Event::Note("Không tạo được luồng Whisper.".into()))
                        }
                    }
                }
            },
        );
        if let Err(e) = result
            && valid()
        {
            self.post(0, Event::Failed(e))
        }
    }
}

pub fn microphone(hwnd: HWND) {
    if agent::active() {
        return;
    }
    let Some(s) = session() else { return };
    let enable = !s.mic.load(SeqCst);
    if enable && let Err(e) = voice::root() {
        ai::display(hwnd, e);
        return;
    }
    s.turn.fetch_add(1, SeqCst);
    let epoch = s.epoch.fetch_add(1, SeqCst) + 1;
    s.level.store(0, SeqCst);
    s.mic.store(enable, SeqCst);
    view::animate(hwnd);
    s.dialog.lock().unwrap().status = "";
    if enable
        && std::thread::Builder::new()
            .spawn(move || s.listen(epoch))
            .is_err()
    {
        stop(hwnd);
        error("Không khởi động được luồng micro.");
    }
}

pub fn prepare(hwnd: HWND) {
    if active() {
        stop(hwnd);
        return;
    }
    if agent::active() || ai::active() || voice::active() {
        return;
    }
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            reveal(hwnd);
        }
        let edit = GetDlgItem(hwnd, EDIT_ID);
        SetWindowTextW(edit, w!("live"));
        SetFocus(edit);
        SendMessageW(
            edit,
            windows_sys::Win32::UI::Controls::EM_SETSEL,
            usize::MAX,
            -1,
        );
    }
}
pub fn start(hwnd: HWND, mic: bool) {
    if active() || ai::active() || agent::active() || voice::active() {
        return;
    }
    if mic && let Err(e) = voice::root() {
        return error(e);
    }
    let area = unsafe {
        if GetForegroundWindow() != hwnd {
            return;
        }
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r);
        let Some(a) = capture::monitor(POINT {
            x: r.left.midpoint(r.right),
            y: r.top.midpoint(r.bottom),
        }) else {
            return error("Không tìm thấy màn hình.");
        };
        if RegisterHotKey(hwnd, ESC, MOD_NOREPEAT, VK_ESCAPE as u32) == 0 {
            return error("Không giữ được phím Esc để dừng Live.");
        }
        if SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) == 0 {
            UnregisterHotKey(hwnd, ESC);
            return error("Windows không cho phép loại bảng Moxni khỏi ảnh chụp.");
        }
        a
    };
    let s = Arc::new(Session {
        area,
        id: NEXT.fetch_add(1, SeqCst),
        hwnd: hwnd as usize,
        since: Instant::now(),
        alive: AtomicBool::new(true),
        mic: AtomicBool::new(false),
        epoch: AtomicUsize::new(0),
        turn: AtomicUsize::new(0),
        level: AtomicUsize::new(0),
        frame: Mutex::new(None),
        dialog: Mutex::new(Dialog::default()),
        events: Mutex::new(VecDeque::new()),
    });
    ai::clear(hwnd);
    *SESSION.lock().unwrap() = Some(s.clone());
    unsafe {
        let edit = GetDlgItem(hwnd, EDIT_ID);
        SetWindowTextW(edit, w!(""));
        SetFocus(edit);
        InvalidateRect(hwnd, null(), 0);
    }
    island::expand(hwnd, false);
    view::animate(hwnd);
    if std::thread::Builder::new()
        .spawn(move || s.watch(area))
        .is_err()
    {
        stop(hwnd);
        return error("Không tạo được luồng màn hình.");
    }
    if mic {
        microphone(hwnd)
    }
}

pub fn stop(hwnd: HWND) {
    let Some(s) = SESSION.lock().unwrap().take() else {
        return;
    };
    s.alive.store(false, SeqCst);
    s.turn.fetch_add(1, SeqCst);
    s.frame.lock().unwrap().take();
    ai::interrupt();
    ai::clear(hwnd);
    unsafe {
        UnregisterHotKey(hwnd, ESC);
        SetWindowDisplayAffinity(hwnd, WDA_NONE);
        if IsWindowVisible(hwnd) == 0 {
            SetTimer(hwnd, pet::RESTORE, 200, None);
        }
        SetWindowTextW(GetDlgItem(hwnd, EDIT_ID), w!(""));
        InvalidateRect(hwnd, null(), 0);
        island::expand(hwnd, false);
    }
}

pub fn send(hwnd: HWND) {
    let Some(s) = session() else { return };
    let q = input(hwnd);
    let q = q.trim();
    if q.is_empty() {
        return;
    }
    if apps::opening(q) && !q.ends_with('?') {
        s.turn.fetch_add(1, SeqCst);
        ai::interrupt();
        ai::clear(hwnd);
        unsafe {
            SetWindowTextW(GetDlgItem(hwnd, EDIT_ID), w!(""));
        }
        island::expand(hwnd, false);
        if let moxni_core::voice::Intent::Open(title) = moxni_core::voice::route(q)
            && let Some(cmd) = search(title).first()
        {
            return launch_command(hwnd, cmd);
        }
        return apps::launch(hwnd, q);
    }
    let Some(frame) = s.sample() else {
        ai::display(hwnd, "Chờ khung hình mới rồi nhấn Enter.");
        return;
    };
    s.turn.fetch_add(1, SeqCst);
    unsafe {
        SetWindowTextW(GetDlgItem(hwnd, EDIT_ID), w!(""));
    }
    ask(hwnd, &s, q.to_string(), frame);
}
fn ask(hwnd: HWND, s: &Session, q: String, image: Vec<u8>) {
    ai::interrupt();
    agent::cancel(hwnd);
    let history = {
        let mut d = s.dialog.lock().unwrap();
        d.last = q.clone();
        d.status = "";
        d.history.iter().cloned().collect()
    };
    if let Some(goal) = agent::command(&q) {
        if s.mic.load(SeqCst) {
            microphone(hwnd)
        }
        agent::remember(hwnd);
        island::expand(hwnd, true);
        return agent::start(hwnd, goal);
    }
    island::expand(hwnd, true);
    ai::request(hwnd, &q, Some(image), Some(history));
}
pub fn answered(text: &str) {
    if let Some(s) = session() {
        s.dialog.lock().unwrap().remember(text)
    }
}
pub fn dispatch(hwnd: HWND, id: usize) {
    let Some(s) = session().filter(|s| s.id == id) else {
        return;
    };
    loop {
        let Some((turn, event)) = s.events.lock().unwrap().pop_front() else {
            break;
        };
        if turn != 0 && s.turn.load(SeqCst) != turn {
            continue;
        }
        match event {
            Event::Started => {
                ai::interrupt();
                ai::clear(hwnd);
                island::expand(hwnd, false);
                view::animate(hwnd);
                {
                    let mut d = s.dialog.lock().unwrap();
                    d.last.clear();
                    d.status = "Đang nghe";
                }
            }
            Event::Decoding => s.dialog.lock().unwrap().status = "Nhận diện",
            Event::Question(q, img) => {
                let key = q.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
                if matches!(key.as_str(), "dừng phiên" | "kết thúc phiên" | "dừng live") {
                    stop(hwnd);
                    return;
                }
                ask(hwnd, &s, q, img)
            }
            Event::Note(msg) => {
                s.dialog.lock().unwrap().status = "";
                ai::display(hwnd, &msg);
            }
            Event::Failed(msg) => {
                stop(hwnd);
                error(msg);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_dialog() {
        let mut d = Dialog::default();
        for i in 0..4 {
            d.last = format!("câu {i}");
            d.remember(&"ă".repeat(450));
        }
        assert_eq!(d.history.len(), 2);
        assert_eq!(d.history[0].0, "câu 2");
        assert_eq!(d.history[1].1.chars().count(), 340);
    }
}
