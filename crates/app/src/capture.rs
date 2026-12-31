use super::*;
use windows_sys::Win32::{Graphics::Dwm::DwmFlush, System::DataExchange::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area(pub i32, pub i32, pub i32, pub i32);
impl Area {
    pub fn width(self) -> i32 {
        self.2.saturating_sub(self.0)
    }
    pub fn height(self) -> i32 {
        self.3.saturating_sub(self.1)
    }
    pub fn contains(self, p: POINT) -> bool {
        (self.0..self.2).contains(&p.x) && (self.1..self.3).contains(&p.y)
    }
    pub fn intersection(self, other: Self) -> Option<Self> {
        let a = Self(
            self.0.max(other.0),
            self.1.max(other.1),
            self.2.min(other.2),
            self.3.min(other.3),
        );
        (a.width() > 0 && a.height() > 0).then_some(a)
    }
}

pub fn cursor() -> Option<POINT> {
    let mut p = POINT::default();
    (unsafe { GetCursorPos(&mut p) } != 0).then_some(p)
}

pub fn monitor(p: POINT) -> Option<Area> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    unsafe {
        if GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONULL), &mut info) == 0 {
            return None;
        }
    }
    let r = info.rcMonitor;
    Some(Area(r.left, r.top, r.right, r.bottom))
}

struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

// One blit from the visible desktop into a Windows-owned compatible bitmap.
// Always restore the DC before passing ownership to the clipboard.
fn grab(area: Area) -> Option<Bitmap> {
    let (w, h) = (area.width(), area.height());
    if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 40_000_000 {
        return None;
    }
    unsafe {
        let src = GetDC(null_mut());
        if src.is_null() {
            return None;
        }
        let dst = CreateCompatibleDC(src);
        let image = Bitmap(CreateCompatibleBitmap(src, w, h));
        let mut ok = false;
        if !dst.is_null() {
            if !image.0.is_null() {
                let prev = SelectObject(dst, image.0);
                if !prev.is_null() {
                    ok = BitBlt(dst, 0, 0, w, h, src, area.0, area.1, SRCCOPY | CAPTUREBLT) != 0;
                    SelectObject(dst, prev);
                }
            }
            DeleteDC(dst);
        }
        ReleaseDC(null_mut(), src);
        ok.then_some(image)
    }
}

pub fn copy(hwnd: HWND, area: Area) {
    unsafe {
        if DwmFlush() < 0 {
            return error("Chưa đồng bộ được màn hình. Hãy thử lại.");
        }
        let Some(image) = grab(area) else {
            return error("Không thể chụp vùng hiển thị.");
        };
        if OpenClipboard(hwnd) == 0 {
            return error("Clipboard đang bận. Hãy thử lại.");
        }
        const CF_BITMAP: u32 = 2;
        let ok = EmptyClipboard() != 0 && !SetClipboardData(CF_BITMAP, image.0).is_null();
        CloseClipboard();
        if ok {
            std::mem::forget(image)
        } else {
            error("Không thể sao chép ảnh.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clip_negative_origin_and_edges() {
        let m = Area(-1920, 0, 0, 1080);
        let a = Area(-300, -10, 400, 500).intersection(m).unwrap();
        assert_eq!(a, Area(-300, 0, 0, 500));
        assert!(a.contains(POINT { x: -1, y: 499 }));
        assert!(!a.contains(POINT { x: 0, y: 0 }));
        assert!(Area(0, 0, 10, 10).intersection(m).is_none());
        assert!(Area(-1, 40, -2, 60).intersection(m).is_none());
    }
    #[test]
    fn reject_invalid_size() {
        assert!(grab(Area(0, 0, i32::MAX, i32::MAX)).is_none());
        assert!(grab(Area(0, 0, 0, 1)).is_none());
    }
    #[test]
    #[ignore = "requires interactive desktop"]
    fn desktop_bitmap() {
        let p = cursor().unwrap();
        let Area(x, y, ..) = monitor(p).unwrap();
        let image = grab(Area(x, y, x + 40, y + 24)).unwrap();
        let mut meta = BITMAP::default();
        unsafe {
            assert_ne!(
                GetObjectW(
                    image.0,
                    size_of::<BITMAP>() as _,
                    (&mut meta as *mut BITMAP).cast()
                ),
                0
            );
        }
        assert_eq!((meta.bmWidth, meta.bmHeight), (40, 24));
    }
}
