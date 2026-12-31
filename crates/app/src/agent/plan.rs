//! Bind the model's single JSON choice to the current window and UIA snapshot.
use super::*;
use driver::{Host, Observation};
use moxni_core::normalize;
use serde_json::{Value, json};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Field,
    Toggle,
    Choice,
    Button,
}
#[derive(Debug)]
pub struct Control {
    pub label: String,
    pub kind: Kind,
}
pub struct WindowsHost {
    id: usize,
    task: String,
    target: Option<TargetWindow>,
    desk: Option<desktop::Desktop>,
    pending: Option<String>,
    completed: Vec<String>,
    waits: u8,
    text: Option<String>,
    typed: bool,
    last_point: Option<POINT>,
    opened: bool,
}
fn risky(text: &str) -> bool {
    let words = format!(
        " {} ",
        normalize(text)
            .split(|c: char| !c.is_alphanumeric())
            .collect::<Vec<_>>()
            .join(" ")
    );
    [
        "xoa",
        "delete",
        "remove",
        "erase",
        "clear",
        "trash",
        "discard",
        "huy don",
        "gui",
        "send",
        "submit",
        "post",
        "publish",
        "dang",
        "chia se",
        "share",
        "ghi de",
        "overwrite",
        "replace",
        "save",
        "luu",
        "pay",
        "payment",
        "thanh toan",
        "buy",
        "checkout",
        "purchase",
        "mua",
        "dat hang",
        "chuyen tien",
        "transfer",
        "uninstall",
        "format",
        "reset",
        "confirm",
        "xac nhan",
        "dong y",
        "ok",
        "yes",
        "enter",
    ]
    .iter()
    .any(|s| words.contains(&format!(" {s} ")))
}
fn data(goal: &str) -> Option<String> {
    for part in goal.split(" rồi ") {
        let (verb, rest) = part.trim().split_once(' ')?;
        if !matches!(
            normalize(verb).as_str(),
            "go" | "nhap" | "dien" | "type" | "fill"
        ) {
            continue;
        }
        let rest = rest.trim();
        if normalize(rest).starts_with("vao ") || rest == "vào" {
            return None;
        }
        let text = if let Some(quoted) = rest.strip_prefix('"') {
            quoted.split_once('"')?.0
        } else {
            rest.split(" vào ").next()?.trim()
        };
        if !text.is_empty() && text.len() < 512 && !text.chars().any(char::is_control) {
            return Some(text.into());
        }
    }
    None
}
fn split_open(goal: &str) -> (Option<String>, String) {
    if !apps::opening(goal) {
        return (None, goal.into());
    }
    let rest = goal.split_once(' ').map_or("", |s| s.1).trim();
    let (name, next) = rest
        .split_once(',')
        .or_else(|| rest.split_once(" rồi "))
        .or_else(|| rest.split_once(" và "))
        .unwrap_or((rest, ""));
    let name = name
        .trim()
        .trim_matches('"')
        .trim_start_matches("ứng dụng ")
        .trim_start_matches("app ");
    let name = match moxni_core::voice::route(&format!("mở {name}")) {
        moxni_core::voice::Intent::Open(title) => title.to_owned(),
        _ => name.to_owned(),
    };
    (
        Some(name),
        next.trim().trim_start_matches("rồi ").to_owned(),
    )
}
impl WindowsHost {
    pub fn new(id: usize, goal: &str, target: Option<TargetWindow>) -> Self {
        let (pending, task) = split_open(goal);
        let text = data(&task);
        Self {
            id,
            task,
            target,
            desk: None,
            pending,
            completed: vec![],
            waits: 0,
            text,
            typed: false,
            last_point: None,
            opened: false,
        }
    }
    fn check(&self) -> Result<()> {
        if !running(self.id) {
            return Err(STOP);
        }
        if let Some(p) = self.last_point
            && !capture::cursor().is_some_and(|c| c.x == p.x && c.y == p.y)
        {
            return Err(STOP);
        }
        Ok(())
    }
    fn launch(&mut self, name: &str) -> Result<Value> {
        let before = TargetWindow::current();
        let pid = apps::open(name)?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            self.check()?;
            std::thread::sleep(Duration::from_millis(100));
            if let Some(win) = TargetWindow::current()
                && win.valid().is_ok()
            {
                let title = normalize(&win.title());
                let name = normalize(name);
                let matched = title.contains(&name)
                    || match name.as_str() {
                        "ghi chu" => title.contains("notepad"),
                        "may tinh" => title.contains("calculator"),
                        "tep va thu muc" => title.contains("explorer") || title.contains("home"),
                        "cai dat" | "am thanh" | "man hinh" | "wi-fi" | "bluetooth" => {
                            title.contains("settings")
                        }
                        _ => false,
                    };
                if win.pid == pid
                    || matched
                        && (before.is_none_or(|w| w.handle != win.handle)
                            || start.elapsed() > Duration::from_millis(600))
                {
                    self.target = Some(win);
                    self.pending = None;
                    self.opened = true;
                    return Ok(json!({"foreground_pid":win.pid,"app":name}));
                }
            }
        }
        Err("Đã yêu cầu mở ứng dụng nhưng chưa xác minh được cửa sổ đích.")
    }
}
impl Host for WindowsHost {
    fn observe(&mut self) -> Result<Observation> {
        self.check()?;
        let mut options = vec![];
        let mut state = json!({"opened":self.opened,"verified":self.completed.len()});
        let mut image = None;
        let mut question = String::new();
        if let Some(name) = &self.pending {
            if !name.is_empty() {
                options.push(json!({"action":"open_app","name":name}))
            } else {
                question = "Bạn muốn mở ứng dụng nào?".into()
            }
        } else if self.opened && self.task.is_empty() {
            let t = self.target.ok_or(STOP)?;
            t.valid()?;
            state["window"] = json!(t.title());
            options.push(json!({"action":"done"}));
        } else if let Some(t) = self.target {
            let settling = Instant::now();
            while TargetWindow::current().is_none_or(|w| w.handle != t.handle)
                && settling.elapsed() < Duration::from_secs(2)
                && self.last_point.is_none()
            {
                self.check()?;
                std::thread::sleep(Duration::from_millis(30));
            }
            if TargetWindow::current().is_none_or(|w| w.handle != t.handle)
                || !live::permits(t.hwnd())
            {
                return Err(STOP);
            }
            let task = normalize(&self.task);
            let mut controls = vec![];
            let desk = desktop::Desktop::open(t)?;
            // The model cannot click text merely because it appeared on screen.
            // Data supplied for typing must never authorize another action.
            let scope = if let Some(value) = &self.text {
                task.replacen(&normalize(value), " ", 1)
            } else {
                task.clone()
            };
            let words = format!(" {} ", scope.replace([',', '.', '"'], " "));
            let has = |terms: &[&str]| scope.split_whitespace().any(|w| terms.contains(&w));
            let need_type = has(&["nhap", "dien", "go", "type", "fill"]);
            let named_field = scope.contains(" vao ");
            let only_field = desk.items.iter().filter(|c| c.kind == Kind::Field).count() == 1;
            for (i, c) in desk.items.iter().enumerate() {
                let label = normalize(&c.label);
                let field = c.kind == Kind::Field;
                if !(words.contains(&format!(" {label} "))
                    || field && need_type && !named_field && only_field)
                {
                    continue;
                }
                if field && !need_type && !has(&["bam", "click", "nhan", "chon"]) {
                    continue;
                }
                if !field
                    && !scope.split_whitespace().any(|w| {
                        matches!(
                            w,
                            "bam"
                                | "click"
                                | "nhan"
                                | "chon"
                                | "bat"
                                | "tat"
                                | "tich"
                                | "dau"
                                | "select"
                                | "gui"
                                | "xoa"
                                | "thanh"
                        )
                    })
                {
                    continue;
                }
                if controls.len() >= 32 {
                    break;
                }
                let focused = desk.focused(i);
                let on = desk.selected(i);
                if desk
                    .items
                    .iter()
                    .filter(|v| v.kind == c.kind && normalize(&v.label) == label)
                    .count()
                    != 1
                {
                    continue;
                }
                let key = format!("{}:{label}", t.handle);
                if self.completed.contains(&key) {
                    continue;
                }
                if field && self.typed {
                    continue;
                }
                if c.kind == Kind::Toggle
                    && ((on == Some(true) && has(&["bat"])) || (on == Some(false) && has(&["tat"])))
                {
                    continue;
                }
                let action = if field && focused && need_type {
                    let Some(value) = &self.text else { continue };
                    json!({"action":"type","id":i,"text":value})
                } else {
                    if field && need_type && self.text.is_none() {
                        continue;
                    }
                    json!({"action":"click","id":i})
                };
                controls.push(json!([i, format!("{:?}", c.kind), c.label, focused, on]));
                options.push(action);
            }
            for key in ["ctrl+f", "tab", "enter", "alt+tab", "ctrl+s", "delete"] {
                if scope
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '+')
                    .any(|v| v == key)
                    && !self.completed.contains(&key.to_owned())
                {
                    options.push(json!({"action":"hotkey","keys":key}))
                }
            }
            if scope
                .split_whitespace()
                .any(|s| matches!(s, "scroll" | "cuon"))
                && !self.completed.iter().any(|s| s == "scroll")
            {
                options.push(
                    json!({"action":"scroll","direction":if has(&["len","up"]){"up"}else{"down"}}),
                )
            }
            let expected = scope.split(" roi ").count();
            let finished = self.completed.len() >= expected
                && (!need_type || self.typed)
                && options.is_empty();
            if finished {
                options.clear();
                options.push(json!({"action":"done"}));
            } else if self.waits < 2
                && (has(&["cho", "wait"])
                    || options.is_empty() && (self.opened || !self.completed.is_empty()))
            {
                options.push(json!({"action":"wait","ms":500}));
            }
            if need_type && self.text.is_none() {
                options.clear();
                question = "Bạn muốn nhập nội dung gì? Hãy đặt nội dung trong ngoặc kép.".into()
            }
            state["window"] = json!(t.title());
            state["controls"] = json!(controls);
            state["verified_targets"] = json!(
                self.completed
                    .iter()
                    .map(|s| s.split_once(':').map_or(s.as_str(), |v| v.1))
                    .collect::<Vec<_>>()
            );
            state["goal_verified"] = json!(finished);
            state["schema"] =
                json!("id, role, label, focused, selected. click a field to focus before type.");
            self.desk = Some(desk);
            self.last_point = capture::cursor();
            image = live::sample()?;
        } else {
            question = "Hãy mở cửa sổ cần thao tác và gọi lại Moxni.".into()
        }
        Ok(Observation {
            state,
            options,
            image,
            question,
        })
    }
    fn execute(&mut self, a: &Value) -> Result<Value> {
        self.check()?;
        let action = a["action"].as_str().ok_or(STOP)?;
        if action == "open_app" {
            let name = a["name"].as_str().ok_or(STOP)?;
            if risky(name) {
                confirm(&format!("Mở {name:?}?"))?;
                self.check()?;
            }
            return self.launch(name);
        }
        if action == "wait" {
            self.waits += 1;
            std::thread::sleep(Duration::from_millis(500));
            self.check()?;
            if normalize(&self.task).starts_with("cho ") || self.task.starts_with("wait ") {
                self.completed.push("wait".into())
            }
            return Ok(json!({"waited_ms":500}));
        }
        let t = self.target.ok_or(STOP)?;
        let desk = self.desk.take().ok_or(STOP)?;
        let index = a["id"].as_u64().unwrap_or(u64::MAX) as usize;
        let item = desk.items.get(index);
        let label = item.map_or_else(
            || a["keys"].as_str().unwrap_or(action),
            |c| c.label.as_str(),
        );
        if risky(label) || label == "ctrl+s" || risky(&self.task) && action == "click" {
            confirm(&format!(
                "{} • {} {:?}\nCho phép thực hiện bước này?",
                t.title(),
                action,
                label
            ))?;
            self.last_point = capture::cursor();
        }
        self.check()?;
        let result = desk.act(self.id, self.completed.len() + 1, a)?;
        self.target = TargetWindow::current();
        if action == "type" {
            self.typed = true
        }
        if action != "click" || self.text.is_none() || !item.is_some_and(|c| c.kind == Kind::Field)
        {
            self.completed.push(if item.is_some() {
                format!("{}:{}", t.handle, normalize(label))
            } else {
                label.into()
            });
        }
        self.last_point = capture::cursor();
        Ok(result)
    }
    fn finish(&self) -> Result<String> {
        self.check()?;
        let t = self.target.ok_or(STOP)?;
        t.valid()?;
        if self.completed.is_empty() && !self.opened {
            return Err(STOP);
        }
        Ok(format!(
            "{} • {} bước có phản hồi từ Windows. Hãy kiểm tra kết quả cuối.",
            t.title(),
            self.completed.len() + usize::from(self.opened)
        ))
    }
}
#[test]
fn action_limits() {
    assert_eq!(split_open("mở Excel, tạo bảng").1, "tạo bảng");
    assert!(risky("Gửi ngay") && risky("XÓA") && risky("Thanh toán") && risky("Overwrite"));
    assert_eq!(
        data("nhập \"Xin chào\" vào Tên").as_deref(),
        Some("Xin chào")
    );
    assert_eq!(data("bấm Xem"), None);
    assert_eq!(data("nhập vào ô Tên"), None);
}
