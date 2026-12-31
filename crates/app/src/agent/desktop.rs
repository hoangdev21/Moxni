#![allow(non_upper_case_globals)] // UI Automation identifiers follow the Windows SDK.
use super::*;
use plan::{Control, Kind};
use serde_json::{Value, json};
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
                        | UIA_ListItemControlTypeId
                        | UIA_DataItemControlTypeId
                        | UIA_TreeItemControlTypeId,
                    ) => Kind::Choice,
                    Ok(
                        UIA_ButtonControlTypeId
                        | UIA_HyperlinkControlTypeId
                        | UIA_MenuItemControlTypeId
                        | UIA_SplitButtonControlTypeId
                        | UIA_ComboBoxControlTypeId
                        | UIA_HeaderItemControlTypeId
                        | UIA_MenuControlTypeId
                        | UIA_ThumbControlTypeId,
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

    fn click(&self, index: usize, guard: &mut Guard, step: usize) -> Result<()> {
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
            let cursor =
                pointer::Pointer::new(&format!("Moxni • {step}  Bấm {}", self.items[index].label))?;
            let start = Instant::now();
            loop {
                guard.check()?;
                let t = (start.elapsed().as_secs_f32() / 0.38).min(1.);
                let k = t * t * (3. - 2. * t);
                let point = POINT {
                    x: origin.x + (dx as f32 * k).round() as i32,
                    y: origin.y + (dy as f32 * k).round() as i32,
                };
                if SetCursorPos(point.x, point.y) == 0 {
                    return Err(INPUT_ERROR);
                }
                guard.point = point;
                cursor.frame(point, 0);
                if t >= 1. {
                    break;
                }
                std::thread::sleep(Duration::from_millis(12));
            }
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
            send(&click)?;
            for pulse in [2, 4, 6, 8, 11, 13] {
                if !running(guard.id) {
                    return Err(STOP);
                }
                cursor.frame(p, pulse);
                std::thread::sleep(Duration::from_millis(15));
            }
            Ok(())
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

impl Desktop {
    pub fn focused(&self, index: usize) -> bool {
        unsafe {
            self.elements[index]
                .CurrentHasKeyboardFocus()
                .is_ok_and(|v| v.as_bool())
        }
    }
    pub fn selected(&self, index: usize) -> Option<bool> {
        let e = &self.elements[index];
        unsafe {
            match self.items[index].kind {
                Kind::Toggle => e
                    .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                    .ok()?
                    .CurrentToggleState()
                    .ok()
                    .map(|v| v == ToggleState_On),
                Kind::Choice => e
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                        UIA_SelectionItemPatternId,
                    )
                    .ok()?
                    .CurrentIsSelected()
                    .ok()
                    .map(|v| v.as_bool()),
                _ => None,
            }
        }
    }
    pub fn act(&self, id: usize, step: usize, a: &Value) -> Result<Value> {
        let mut guard = Guard::begin(id, self.target)?;
        let index = a["id"].as_u64().unwrap_or(u64::MAX) as usize;
        let action = a["action"].as_str().ok_or(STOP)?;
        let mut label = String::new();
        if matches!(action, "click" | "type") {
            label = self.items.get(index).ok_or(CHANGED)?.label.clone();
            self.validate(index)?;
        }
        if action == "type" {
            let text = a["text"].as_str().ok_or(FIELD)?;
            let e = self.validate(index)?;
            let pattern =
                unsafe { e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
                    .map_err(|_| FIELD)?;
            if !self.focused(index) || unsafe { check(pattern.CurrentIsReadOnly())? }.as_bool() {
                return Err(FIELD);
            }
            let old = unsafe { check(pattern.CurrentValue())? }.to_string();
            if old == text {
                return Ok(json!({"value_match":true}));
            }
            if !old.is_empty() {
                confirm(&format!("Ghi đè nội dung ô {label:?} bằng {text:?}?"))?;
                guard = Guard::begin(id, self.target)?;
                self.validate(index)?;
                if !self.focused(index) || unsafe { check(pattern.CurrentValue())? } != old {
                    return Err(CHANGED);
                }
                // Replace only this exact UIA element. No global Select All.
                guard.check()?;
                unsafe {
                    check(pattern.SetValue(&windows::core::BSTR::from(text)))?;
                }
            } else {
                guard.check()?;
                if !self.focused(index) {
                    return Err(CHANGED);
                }
                send(&keyboard(text))?;
            }
            guard.wait(|| Ok(unsafe { check(pattern.CurrentValue())? } == text))?;
            return Ok(json!({"field":index,"value_match":true}));
        }
        let before = self.labels()?;
        let title = self.target.title();
        let focused = unsafe { self.ui.GetFocusedElement().ok() };
        let selected = if action == "click" {
            self.selected(index)
        } else {
            None
        };
        let mut switch = false;
        match action {
            "click" => self.click(index, &mut guard, step)?,
            "scroll" => {
                guard.check()?;
                if unsafe { GetAncestor(WindowFromPoint(guard.point), GA_ROOT) }
                    != self.target.hwnd()
                {
                    return Err("Đặt chuột trên vùng cần cuộn rồi thử lại.");
                }
                let delta = if a["direction"] == "down" {
                    -360i32
                } else {
                    360
                };
                send(&[INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: MOUSEEVENTF_WHEEL,
                            mouseData: delta as _,
                            ..Default::default()
                        },
                    },
                }])?;
            }
            "hotkey" => {
                let keys: &[u16] = match a["keys"].as_str() {
                    Some("ctrl+f") => &[VK_CONTROL, VK_F],
                    Some("tab") => &[VK_TAB],
                    Some("enter") => &[VK_RETURN],
                    Some("alt+tab") => {
                        switch = true;
                        &[VK_MENU, VK_TAB]
                    }
                    Some("ctrl+s") => &[VK_CONTROL, VK_S],
                    Some("delete") => &[VK_DELETE],
                    _ => return Err(STOP),
                };
                let input = |key: u16, flags| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: key,
                            dwFlags: flags,
                            ..Default::default()
                        },
                    },
                };
                let events: Vec<_> = keys
                    .iter()
                    .map(|k| input(*k, 0))
                    .chain(keys.iter().rev().map(|k| input(*k, KEYEVENTF_KEYUP)))
                    .collect();
                guard.check()?;
                send(&events)?;
            }
            _ => return Err(STOP),
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(2500) {
            if !running(id) {
                return Err(STOP);
            }
            if let Some(new) = TargetWindow::current()
                && new.handle != self.target.handle
            {
                if switch
                    || new.pid == self.target.pid
                    || unsafe { GetWindow(new.hwnd(), GW_OWNER) } == self.target.hwnd()
                {
                    return Ok(json!({"window_changed":true}));
                }
                return Err(STOP);
            }
            guard.check()?;
            if selected.is_some()
                && self.selected(index) != selected
                && self.selected(index).is_some()
            {
                return Ok(json!({"id":index,"selected":self.selected(index)}));
            }
            if !switch && (self.target.title() != title || self.labels()? != before) {
                return Ok(json!({"ui_changed":true}));
            }
            if !switch
                && action != "scroll"
                && let Some(old) = &focused
                && let Ok(new) = unsafe { self.ui.GetFocusedElement() }
                && unsafe { self.ui.CompareElements(old, &new) }.is_ok_and(|v| !v.as_bool())
            {
                return Ok(json!({"focus_changed":true}));
            }
            std::thread::sleep(Duration::from_millis(65));
        }
        Err(WRONG)
    }
}
