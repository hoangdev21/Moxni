use super::*;
use capture::Area;
const NAME: *const u16 = w!("Moxni.Highlight");

unsafe extern "system" fn draw(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => HTTRANSPARENT as _,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                let mut title = [0u16; 256];
                let len = GetWindowTextW(h, title.as_mut_ptr(), 256);
                let brush = GetStockObject(DC_BRUSH);
                SetDCBrushColor(dc, if len == 0 { 0xcde584 } else { 0x211b16 });
                FillRect(dc, &r, brush);
                if len > 0 {
                    let f = view::font(15, 600);
                    let prev = SelectObject(dc, f);
                    SetBkMode(dc, TRANSPARENT as _);
                    SetTextColor(dc, 0xcde584);
                    r.left += 10;
                    r.right -= 10;
                    DrawTextW(
                        dc,
                        title.as_ptr(),
                        len,
                        &mut r,
                        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                    SelectObject(dc, prev);
                    DeleteObject(f);
                }
                EndPaint(h, &ps);
                0
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }
}

pub struct Overlay {
    frame: HWND,
    tag: HWND,
    last: Option<(Option<Area>, String, Area)>,
}
impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            for h in [self.frame, self.tag] {
                if !h.is_null() {
                    DestroyWindow(h);
                }
            }
        }
    }
}

impl Overlay {
    pub fn new() -> Option<Self> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(draw),
                hInstance: instance,
                lpszClassName: NAME,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return None;
            }
            let make = || {
                let h = CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_NOACTIVATE
                        | WS_EX_TRANSPARENT
                        | WS_EX_TOOLWINDOW
                        | WS_EX_TOPMOST,
                    NAME,
                    w!(""),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                );
                if !h.is_null() && SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA) == 0 {
                    DestroyWindow(h);
                    return null_mut();
                }
                h
            };
            let this = Self {
                frame: make(),
                tag: make(),
                last: None,
            };
            (!this.frame.is_null() && !this.tag.is_null()).then_some(this)
        }
    }

    pub fn show(&mut self, area: Option<Area>, text: String, screen: Area, p: POINT) {
        let s = view::scale();
        let w = s(540).min(screen.width());
        let h = s(40);
        let x = screen.0 + (screen.width() - w) / 2;
        let y = if p.y < screen.1 + s(86) {
            screen.3 - h - s(20)
        } else {
            screen.1 + s(20)
        };
        let tag = Area(x, y, x + w, y + h);
        let next = (area, text, tag);
        if self.last.as_ref() == Some(&next) {
            return;
        }
        unsafe {
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            if let Some(a) = area {
                let (width, height) = (a.width(), a.height());
                let t = s(3);
                // A hollow region avoids painting or intercepting the interior.
                let outer = CreateRectRgn(0, 0, width, height);
                if width > 2 * t && height > 2 * t {
                    let inner = CreateRectRgn(t, t, width - t, height - t);
                    if inner.is_null() || CombineRgn(outer, outer, inner, RGN_DIFF) == 0 {
                        DeleteObject(inner);
                        DeleteObject(outer);
                        ShowWindow(self.frame, SW_HIDE);
                        return;
                    }
                    DeleteObject(inner);
                }
                if outer.is_null() || SetWindowRgn(self.frame, outer, 1) == 0 {
                    DeleteObject(outer);
                    ShowWindow(self.frame, SW_HIDE);
                    return;
                }
                SetWindowPos(self.frame, HWND_TOPMOST, a.0, a.1, width, height, flags);
            } else {
                ShowWindow(self.frame, SW_HIDE);
            }
            SetWindowTextW(self.tag, wide(&next.1).as_ptr());
            SetWindowPos(self.tag, HWND_TOPMOST, x, y, w, h, flags);
            InvalidateRect(self.tag, null(), 0);
            self.last = Some(next);
        }
    }
}
