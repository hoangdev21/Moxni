//! Transparent, non-activating launcher. A single PARGB surface is reused
//! until the user opens the keyboard palette.
use super::*;
use std::cell::{Cell, RefCell};
use windows_sys::Win32::Graphics::GdiPlus as gp;
const NAME: *const u16 = w!("Moxni.Pet");
pub const RESTORE: usize = 96;
const FRAME: usize = 97;
const SIDE: i32 = 88;
thread_local! {
    static PET:Cell<HWND>=const{Cell::new(null_mut())};
    static SURFACE:RefCell<Option<Surface>>=const{RefCell::new(None)};
}
const PNG: &[u8] = include_bytes!("../../../assets/pet64.png");
pub fn icon() -> HICON {
    let png = PNG;
    unsafe {
        CreateIconFromResourceEx(
            png.as_ptr(),
            png.len() as _,
            1,
            0x30000,
            64,
            64,
            LR_DEFAULTCOLOR,
        )
    }
}
struct Surface {
    dc: HDC,
    old: HGDIOBJ,
    dib: HBITMAP,
    image: *mut gp::GpBitmap,
    g: *mut gp::GpGraphics,
    brush: *mut gp::GpSolidFill,
    size: i32,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.brush.is_null() {
                gp::GdipDeleteBrush(self.brush.cast());
            }
            if !self.g.is_null() {
                gp::GdipDeleteGraphics(self.g);
            }
            if !self.image.is_null() {
                gp::GdipDisposeImage(self.image.cast());
            }
            SelectObject(self.dc, self.old);
            DeleteObject(self.dib);
            DeleteDC(self.dc);
        }
    }
}
impl Surface {
    fn new() -> Option<Self> {
        unsafe {
            let n = view::scale()(SIDE);
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
            info.bmiHeader.biWidth = n;
            info.bmiHeader.biHeight = -n;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dib.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, dib);
            let mut s = Self {
                dc,
                old,
                dib,
                image: null_mut(),
                g: null_mut(),
                brush: null_mut(),
                size: n,
            };
            // PixelFormat32bppPARGB matches UpdateLayeredWindow's premultiplied BGRA.
            if gp::GdipCreateBitmapFromScan0(n, n, n * 4, 0xe200b, bits.cast(), &mut s.image) != 0
                || gp::GdipGetImageGraphicsContext(s.image.cast(), &mut s.g) != 0
                || gp::GdipCreateSolidFill(0, &mut s.brush) != 0
            {
                return None;
            }
            gp::GdipSetSmoothingMode(s.g, gp::SmoothingModeAntiAlias);
            Some(s)
        }
    }
    fn circle(&self, x: f32, y: f32, r: f32, color: u32) {
        unsafe {
            let k = self.size as f32 / SIDE as f32;
            gp::GdipSetSolidFillColor(self.brush, color);
            gp::GdipFillEllipse(
                self.g,
                self.brush.cast(),
                (44. + x - r) * k,
                (44. + y - r) * k,
                2. * r * k,
                2. * r * k,
            );
        }
    }
    fn render(&self, h: HWND, at: *const POINT) {
        unsafe {
            let ms = GetTickCount64();
            let angle = std::f32::consts::TAU * (ms % 16000) as f32 / 16000.;
            let pulse = ((angle * 5.).sin() + 1.) * 0.5;
            gp::GdipGraphicsClear(self.g, 0);
            // Monochrome halo with a breathing alpha. Pet and buttons stay flat.
            for i in 0..10 {
                let alpha = (3. + i as f32 * (1. + pulse)) as u32;
                self.circle(
                    0.,
                    0.,
                    42. - i as f32 + 1.2 * pulse,
                    (alpha << 24) | 0xff741e,
                );
            }
            for i in 0..8 {
                let (y, x) = (angle + i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                self.circle(23. * x, 23. * y, 11.3, 0xffac3d1c);
            }
            for i in 0..8 {
                let (y, x) = (angle + i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                self.circle(
                    23. * x,
                    23. * y,
                    10.3,
                    if i % 2 == 0 { 0xffff8138 } else { 0xffffbb45 },
                );
                self.circle(29. * x, 29. * y, 1.6, 0xffffecc0);
            }
            self.circle(0., 0., 25., 0xffffecb2);
            self.circle(0., 0., 23.5, 0xff23182a);
            avatar(self.g, 24, 22);
            gp::GdipFlush(self.g, gp::FlushIntentionSync);
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as _,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as _,
            };
            UpdateLayeredWindow(
                h,
                null_mut(),
                at,
                &SIZE {
                    cx: self.size,
                    cy: self.size,
                },
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }
}
pub fn hide(main: HWND) {
    unsafe {
        KillTimer(main, RESTORE);
        let h = PET.get();
        if !h.is_null() {
            KillTimer(h, FRAME);
            ShowWindow(h, SW_HIDE);
        }
    }
}
pub fn restore(main: HWND) {
    unsafe {
        if IsWindowVisible(main) != 0 {
            KillTimer(main, RESTORE);
            return;
        }
        if inspect::active() || agent::active() {
            return;
        }
        KillTimer(main, RESTORE);
        let h = PET.get();
        if h.is_null() {
            return;
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut monitor);
        let area = monitor.rcWork;
        let at = POINT {
            x: area.left.midpoint(area.right) - view::scale()(SIDE) / 2,
            y: area.top,
        };
        SURFACE.with_borrow(|slot| {
            if let Some(s) = slot {
                s.render(h, &at)
            }
        });
        ShowWindow(h, SW_SHOWNOACTIVATE);
        let mut motion = 1i32;
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut motion as *mut i32).cast(),
            0,
        );
        if motion != 0 {
            SetTimer(h, FRAME, 33, None);
        }
    }
}
unsafe extern "system" fn procedure(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let main = GetWindowLongPtrW(h, GWLP_USERDATA) as HWND;
        match msg {
            WM_TIMER if wp == FRAME => SURFACE.with_borrow(|slot| {
                if let Some(s) = slot {
                    s.render(h, null())
                }
            }),
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as _,
            WM_LBUTTONUP => reveal(main),
            WM_RBUTTONUP => menu(main),
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE if IsWindowVisible(h) != 0 => {
                KillTimer(h, FRAME);
                restore(main);
            }
            WM_CLOSE => {
                PostMessageW(main, WM_CLOSE, 0, 0);
            }
            _ => return DefWindowProcW(h, msg, wp, lp),
        }
        0
    }
}
pub fn start(main: HWND, instance: HINSTANCE, icon: HICON) -> bool {
    unsafe {
        let Some(image) = Avatar::load() else {
            return false;
        };
        AVATAR.set(Some(image));
        let Some(surface) = Surface::new() else {
            return false;
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: NAME,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return false;
        }
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            NAME,
            w!("Moxni"),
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
            return false;
        }
        SetWindowLongPtrW(h, GWLP_USERDATA, main as isize);
        PET.set(h);
        SURFACE.set(Some(surface));
        restore(main);
        true
    }
}
pub fn shutdown() {
    let h = PET.replace(null_mut());
    if !h.is_null() {
        unsafe {
            DestroyWindow(h);
        }
    }
    SURFACE.set(None);
    AVATAR.set(None);
}

// GDI+ needs the backing stream to outlive the decoded PNG.
struct Avatar {
    image: *mut gp::GpImage,
    _stream: windows::core::IUnknown,
}
thread_local! {static AVATAR:RefCell<Option<Avatar>>=const{RefCell::new(None)};}
impl Avatar {
    fn load() -> Option<Self> {
        use windows::core::Interface;
        unsafe {
            let stream = SHCreateMemStream(PNG.as_ptr(), PNG.len() as _);
            if stream.is_null() {
                return None;
            }
            let owner = windows::core::IUnknown::from_raw(stream);
            let mut image = null_mut();
            if gp::GdipLoadImageFromStream(stream, &mut image) != 0 {
                return None;
            }
            Some(Self {
                image,
                _stream: owner,
            })
        }
    }
}
impl Drop for Avatar {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDisposeImage(self.image);
        }
    }
}
pub fn avatar(g: *mut gp::GpGraphics, x: i32, y: i32) {
    let s = view::scale();
    AVATAR.with_borrow(|a| {
        if let Some(a) = a {
            unsafe {
                gp::GdipSetInterpolationMode(g, gp::InterpolationModeHighQualityBicubic);
                gp::GdipDrawImageRectI(g, a.image, s(x), s(y), s(40), s(40));
            }
        }
    });
}
