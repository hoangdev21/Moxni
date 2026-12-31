#![allow(non_upper_case_globals)] // UI Automation identifiers follow the Windows SDK.
use super::*;
use plan::{Action, Control, Kind, Step};
use windows::Win32::{
    Foundation::{HWND as Window, POINT as Point},
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance as create},
    UI::Accessibility::*,
};

type Element = IUIAutomationElement;
const UI: &str = "Không đọc được UI Automation của cửa sổ này.";
const CHANGED: &str = "Phần tử đã đổi, bị che hoặc không còn khả dụng.";
const INPUT_ERROR: &str = "Windows từ chối thao tác hoặc vị trí chuột đã thay đổi.";
const WRONG: &str = "Không xác minh được kết quả. Không lặp lại thao tác.";
const FIELD: &str = "Ô cần nhập phải trống, cho phép nhập và đọc lại được.";

pub struct Desktop {
    ui: IUIAutomation,
    root: Element,
    target: TargetWindow,
    pub items: Vec<Control>,
    elements: Vec<Element>,
}

fn check<T>(result: windows::core::Result<T>) -> Result<T> {
    result.map_err(|_| CHANGED)
}
fn name(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Desktop {
    pub fn open(target: TargetWindow) -> Result<Self> {
        target.valid()?;
        unsafe {
            let ui: IUIAutomation =
                create(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(|_| UI)?;
            let root = check(ui.ElementFromHandle(Window(target.hwnd())))?;
            let mut desk = Self {
                ui,
                root,
                target,
                items: vec![],
                elements: vec![],
            };
            for e in desk.children()? {
                if !eligible(&e) {
                    continue;
                }
                let kind = match e.CachedControlType() {
                    Ok(UIA_EditControlTypeId) => Kind::Field,
                    Ok(UIA_CheckBoxControlTypeId) => Kind::Toggle,
                    Ok(
                        UIA_RadioButtonControlTypeId
                        | UIA_TabItemControlTypeId
                        | UIA_ListItemControlTypeId,
                    ) => Kind::Choice,
                    Ok(
                        UIA_ButtonControlTypeId
                        | UIA_HyperlinkControlTypeId
                        | UIA_MenuItemControlTypeId,
                    ) => Kind::Button,
                    _ => continue,
                };
                let label = name(&e.CachedName().unwrap_or_default().to_string());
                if label.chars().count() > 90
                    || label
                        .chars()
                        .any(|c| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
                {
                    continue;
                }
                if label.is_empty() && kind != Kind::Field {
                    continue;
                }
                let label = if label.is_empty() {
                    "Ô nhập".into()
                } else {
                    label
                };
                desk.items.push(Control { label, kind });
                desk.elements.push(e);
            }
            if desk.items.is_empty() {
                return Err(
                    "Không thấy phần tử được hỗ trợ. Hãy mở cửa sổ ứng dụng trước khi gọi Moxni.",
                );
            }
            Ok(desk)
        }
    }

    fn children(&self) -> Result<Vec<Element>> {
        unsafe {
            let cache = check(self.ui.CreateCacheRequest())?;
            for p in [
                UIA_NativeWindowHandlePropertyId,
                UIA_NamePropertyId,
                UIA_ControlTypePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_IsEnabledPropertyId,
            ] {
                check(cache.AddProperty(p))?;
            }
            let condition = check(self.ui.CreateTrueCondition())?;
            let all = check(self.root.FindAllBuildCache(
                TreeScope_Descendants,
                &condition,
                &cache,
            ))?;
            let n = check(all.Length())?;
            if n > 3000 {
                return Err("Cửa sổ quá phức tạp. Hãy thu hẹp nội dung trước khi chạy.");
            }
            let mut entries: Vec<_> = (0..n).filter_map(|i| all.GetElement(i).ok()).collect();
            // Some WinForms providers expose only the title bar via FindAll.
            // Recover visible HWND-backed controls with the same UIA cache.
            unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> i32 {
                unsafe {
                    let handles = &mut *(lp as *mut Vec<HWND>);
                    if IsWindowVisible(h) != 0 {
                        handles.push(h);
                    }
                    (handles.len() <= 128) as i32
                }
            }
            let mut handles: Vec<HWND> = vec![];
            EnumChildWindows(
                self.target.hwnd(),
                Some(collect),
                (&mut handles as *mut Vec<HWND>) as isize,
            );
            if handles.len() <= 128 {
                let native: Vec<_> = entries
                    .iter()
                    .filter_map(|e| e.CachedNativeWindowHandle().ok())
                    .map(|w| w.0)
                    .collect();
                for h in handles {
                    if !native.contains(&h)
                        && IsChild(self.target.hwnd(), h) != 0
                        && let Ok(e) = self.ui.ElementFromHandleBuildCache(Window(h), &cache)
                        && e.CachedNativeWindowHandle().is_ok_and(|w| w.0 == h)
                    {
                        entries.push(e);
                    }
                }
            }
            Ok(entries)
        }
    }

    fn status(&self, text: &str) -> Result<bool> {
        unsafe {
            for e in self.children()? {
                if eligible(&e) && name(&check(e.CachedName())?.to_string()) == text {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn validate(&self, index: usize) -> Result<&Element> {
        let e = &self.elements[index];
        unsafe {
            if check(e.CurrentIsPassword())?.as_bool()
                || !check(e.CurrentIsEnabled())?.as_bool()
                || check(e.CurrentIsOffscreen())?.as_bool()
                || check(e.CurrentControlType())? != check(e.CachedControlType())?
                || check(e.CurrentName())? != check(e.CachedName())?
            {
                return Err(CHANGED);
            }
        }
        Ok(e)
    }

    fn matches(&self, step: &Step) -> Result<bool> {
        let e = self.validate(step.index)?;
        unsafe {
            match &step.action {
                Action::Fill(text) => {
                    let v: IUIAutomationValuePattern = e
                        .GetCurrentPatternAs(UIA_ValuePatternId)
                        .map_err(|_| FIELD)?;
                    if check(v.CurrentIsReadOnly())?.as_bool() {
                        return Err(FIELD);
                    }
                    let current = check(v.CurrentValue())?.to_string();
                    if current == *text {
                        return Ok(true);
                    }
                    if !current.is_empty() {
                        return Err(FIELD);
                    }
                    Ok(false)
                }
                Action::Set(want) => {
                    let pattern: IUIAutomationTogglePattern =
                        check(e.GetCurrentPatternAs(UIA_TogglePatternId))?;
                    match check(pattern.CurrentToggleState())? {
                        ToggleState_On => Ok(*want),
                        ToggleState_Off => Ok(!*want),
                        _ => Err(CHANGED),
                    }
                }
                Action::Select => {
                    let pattern: IUIAutomationSelectionItemPattern =
                        check(e.GetCurrentPatternAs(UIA_SelectionItemPatternId))?;
                    Ok(check(pattern.CurrentIsSelected())?.as_bool())
                }
                Action::Press(expected) => self.status(expected),
                Action::Click(_) => Ok(false),
            }
        }
    }

    fn click(&self, index: usize, guard: &mut Guard) -> Result<()> {
        if !live::permits(self.target.hwnd()) {
            return Err("Ảnh Live quá cũ hoặc cửa sổ đã rời màn hình.");
        }
        let e = self.validate(index)?;
        unsafe {
            let r = check(e.CurrentBoundingRectangle())?;
            if r.left >= r.right || r.top >= r.bottom {
                return Err(CHANGED);
            }
            let p = POINT {
                x: r.left.midpoint(r.right),
                y: r.top.midpoint(r.bottom),
            };
            let hit = || -> Result<()> {
                let at = check(self.ui.ElementFromPoint(Point { x: p.x, y: p.y }))?;
                if !check(self.ui.CompareElements(&at, e))?.as_bool()
                    || GetAncestor(WindowFromPoint(p), GA_ROOT) != self.target.hwnd()
                {
                    return Err(CHANGED);
                }
                Ok(())
            };
            hit()?;
            guard.check()?;
            let origin = guard.point;
            let dx = p.x - origin.x;
            let dy = p.y - origin.y;
            let frames = (dx.abs().max(dy.abs()) / 100).clamp(1, 10);
            for frame in 1..=frames {
                guard.check()?;
                let point = POINT {
                    x: origin.x + dx * frame / frames,
                    y: origin.y + dy * frame / frames,
                };
                if SetCursorPos(point.x, point.y) == 0 {
                    return Err(INPUT_ERROR);
                }
                guard.point = point;
                if frame < frames {
                    std::thread::sleep(Duration::from_millis(7));
                }
            }
            std::thread::sleep(Duration::from_millis(28));
            hit()?;
            self.validate(index)?;
            guard.check()?;
            let click = [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP].map(|flags| INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            });
            send(&click)
        }
    }

    fn labels(&self) -> Result<Vec<String>> {
        let mut out = vec![];
        for e in self.children()? {
            if eligible(&e) && unsafe { e.CachedControlType() } != Ok(UIA_EditControlTypeId) {
                let label = name(&unsafe { check(e.CachedName())? }.to_string());
                if !label.is_empty() {
                    out.push(label)
                }
            }
        }
        out.sort();
        Ok(out)
    }

    // A click is delivered at most once. Re-resolve each requested label from
    // the new tree, including buttons that did not exist in the initial view.
    fn clicks(
        &self,
        first: usize,
        more: &[String],
        guard: &mut Guard,
        offset: usize,
    ) -> Result<usize> {
        let mut next = None;
        for n in 0..=more.len() {
            let (desk, index) = match &next {
                Some((d, i)) => (d, *i),
                None => (self, first),
            };
            let before = desk.labels()?;
            let title = self.target.title();
            desk.click(index, guard)?;
            guard.wait(|| Ok(self.target.title() != title || desk.labels()? != before))?;
            guard.check()?;
            VERIFIED.store(offset + n + 1, Ordering::Release);
            if let Some(label) = more.get(n) {
                guard.wait(|| {
                    let fresh = Desktop::open(self.target)?;
                    let mut ids = fresh
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| c.kind == Kind::Button && c.label.to_lowercase() == *label)
                        .map(|(i, _)| i);
                    let Some(i) = ids.next() else {
                        return Ok(false);
                    };
                    if ids.next().is_some() {
                        return Err("Nhiều nút trùng tên. Đã dừng.");
                    }
                    next = Some((fresh, i));
                    Ok(true)
                })?;
            }
        }
        guard.check()?;
        Ok(offset + more.len() + 1)
    }

    pub fn run(&self, steps: &[Step], id: usize) -> Result<usize> {
        let mut guard = Guard::begin(id, self.target)?;
        // Validate all actions before the first mutation, then check live state again.
        for step in steps {
            guard.check()?;
            if self.matches(step)? && matches!(step.action, Action::Press(_)) {
                return Err("Nhãn cần chờ đã có sẵn. Hãy chọn một kết quả mới.");
            }
        }
        for (i, step) in steps.iter().enumerate() {
            guard.check()?;
            if let Action::Click(more) = &step.action {
                return self.clicks(step.index, more, &mut guard, i);
            }
            if !self.matches(step)? {
                self.click(step.index, &mut guard)?;
                if let Action::Fill(text) = &step.action {
                    let e = self.validate(step.index)?;
                    let focused = || unsafe {
                        let f = check(self.ui.GetFocusedElement())?;
                        check(self.ui.CompareElements(&f, e)).map(|b| b.as_bool())
                    };
                    guard.wait(focused)?;
                    if !self.matches(step)? {
                        let keys = keyboard(text);
                        guard.check()?;
                        if !focused()? {
                            return Err(CHANGED);
                        }
                        guard.check()?;
                        send(&keys)?;
                    }
                }
                guard.wait(|| match &step.action {
                    Action::Press(label) => self.status(label),
                    Action::Fill(text) => unsafe {
                        let element = self.validate(step.index)?;
                        let value: IUIAutomationValuePattern =
                            check(element.GetCurrentPatternAs(UIA_ValuePatternId))?;
                        let current = check(value.CurrentValue())?.to_string();
                        if !text.starts_with(&current) {
                            return Err(WRONG);
                        }
                        Ok(&current == text)
                    },
                    _ => self.matches(step),
                })?;
            } else if matches!(step.action, Action::Press(_)) {
                return Err("Nhãn đã xuất hiện trước khi nhấn nút. Đã dừng.");
            }
            guard.check()?;
            VERIFIED.store(i + 1, Ordering::Release);
        }
        // Later actions can invalidate earlier states, e.g. two radio buttons.
        for step in steps {
            if !matches!(step.action, Action::Press(_)) && !self.matches(step)? {
                return Err(WRONG);
            }
        }
        guard.check()?;
        Ok(steps.len())
    }
}

fn eligible(e: &Element) -> bool {
    unsafe {
        e.CachedIsPassword().is_ok_and(|v| !v.as_bool())
            && e.CachedIsEnabled().is_ok_and(|v| v.as_bool())
            && e.CachedIsOffscreen().is_ok_and(|v| !v.as_bool())
    }
}

fn keyboard(s: &str) -> Vec<INPUT> {
    s.encode_utf16()
        .flat_map(|scan| {
            [0, KEYEVENTF_KEYUP].map(|flag| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: scan,
                        dwFlags: KEYEVENTF_UNICODE | flag,
                        ..Default::default()
                    },
                },
            })
        })
        .collect()
}

fn send(events: &[INPUT]) -> Result<()> {
    if unsafe { SendInput(events.len() as _, events.as_ptr(), size_of::<INPUT>() as _) }
        != events.len() as u32
    {
        return Err(INPUT_ERROR);
    }
    Ok(())
}

struct Guard {
    target: TargetWindow,
    id: usize,
    point: POINT,
    start: Instant,
}
impl Guard {
    fn begin(id: usize, target: TargetWindow) -> Result<Self> {
        let g = Self {
            target,
            id,
            point: capture::cursor().ok_or(INPUT_ERROR)?,
            start: Instant::now(),
        };
        loop {
            if !running(id) {
                return Err(STOP);
            }
            if g.start.elapsed() > Duration::from_secs(2) {
                return Err("Không thể lấy tiêu điểm. Hãy thả các phím rồi thử lại.");
            }
            if unsafe { GetForegroundWindow() == target.hwnd() } && !held() {
                return Ok(g);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    fn check(&self) -> Result<()> {
        if !running(self.id) || self.start.elapsed() > Duration::from_secs(25) {
            return Err(STOP);
        }
        self.target.valid()?;
        let p = capture::cursor().ok_or(INPUT_ERROR)?;
        if held()
            || unsafe { GetForegroundWindow() != self.target.hwnd() }
            || p.x != self.point.x
            || p.y != self.point.y
        {
            return Err(STOP);
        }
        Ok(())
    }
    fn wait(&self, mut test: impl FnMut() -> Result<bool>) -> Result<()> {
        let now = Instant::now();
        loop {
            self.check()?;
            if test()? {
                return Ok(());
            }
            if now.elapsed() > Duration::from_millis(2200) {
                return Err(WRONG);
            }
            std::thread::sleep(Duration::from_millis(35))
        }
    }
}
fn held() -> bool {
    [
        VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN, VK_ESCAPE, VK_RETURN, VK_LBUTTON,
        VK_RBUTTON,
    ]
    .into_iter()
    .any(|k| unsafe { GetAsyncKeyState(k as i32) < 0 })
}
