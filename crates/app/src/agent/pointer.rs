use super::*;
const CLASS: *const u16 = w!("Moxni.Agent.Pointer");
const CLEAR: u32 = 0xff00ff;
pub struct Pointer(HWND);
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => return HTTRANSPARENT as _,
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as _,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let mut rect = RECT::default();
                GetClientRect(h, &mut rect);
                let s = view::scale();
                let brush = GetStockObject(DC_BRUSH);
                SetDCBrushColor(dc, CLEAR);
                FillRect(dc, &rect, brush);
                let pulse = GetWindowLongPtrW(h, GWLP_USERDATA) as i32;
                let r = s(11 + pulse);
                let x = s(28);
                let pen = CreatePen(PS_SOLID, s(3), 0x45a5ff);
                let prev = SelectObject(dc, pen);
                let old = SelectObject(dc, GetStockObject(NULL_BRUSH));
                Ellipse(dc, x - r, x - r, x + r, x + r);
                SelectObject(dc, GetStockObject(NULL_PEN));
                SelectObject(dc, brush);
                SetDCBrushColor(dc, 0x201712);
                RoundRect(dc, s(54), s(12), rect.right, s(44), s(20), s(20));
                let mut title = [0; 128];
                let len = GetWindowTextW(h, title.as_mut_ptr(), 128);
                let font = view::font(14, 600);
                let orig = SelectObject(dc, font);
                SetBkMode(dc, TRANSPARENT as _);
                SetTextColor(dc, 0x95cdff);
                rect.left = s(66);
                rect.right -= s(8);
                DrawTextW(
                    dc,
                    title.as_ptr(),
                    len,
                    &mut rect,
                    DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
                SelectObject(dc, orig);
                SelectObject(dc, prev);
                SelectObject(dc, old);
                DeleteObject(font);
                DeleteObject(pen);
                EndPaint(h, &ps);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}
impl Pointer {
    pub fn new(label: &str) -> Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let cls = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&cls);
            let h = CreateWindowExW(
                WS_EX_TRANSPARENT
                    | WS_EX_LAYERED
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE,
                CLASS,
                wide(label).as_ptr(),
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
            if h.is_null() {
                return Err("Không tạo được con trỏ Moxni.");
            }
            let p = Self(h);
            if SetLayeredWindowAttributes(h, CLEAR, 255, LWA_COLORKEY) == 0 {
                return Err(STOP);
            }
            SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
            Ok(p)
        }
    }
    pub fn frame(&self, pt: POINT, pulse: i32) {
        unsafe {
            let s = view::scale();
            SetWindowLongPtrW(self.0, GWLP_USERDATA, pulse as isize);
            SetWindowPos(
                self.0,
                HWND_TOPMOST,
                pt.x - s(28),
                pt.y - s(28),
                s(270),
                s(56),
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            if pulse != 0 {
                InvalidateRect(self.0, null(), 0);
            }
            UpdateWindow(self.0);
        }
    }
}
impl Drop for Pointer {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
