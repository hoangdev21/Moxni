//! Top-centred palette. Only the UI thread changes the geometry.
use super::*;
use std::cell::Cell;
pub const BAR: i32 = 56;
const SMALL: i32 = 412;
pub const LIFT: i32 = 64;
const SPEED: u64 = 190;
pub const TIMER: usize = 95;
#[derive(Default, Clone, Copy)]
struct Position {
    mid: i32,
    top: i32,
    open: bool,
    from: f32,
    amount: f32,
    start: u64,
}
thread_local! {static POS:Cell<Position>=Cell::default();}
pub fn open() -> bool {
    POS.get().open
}
pub fn size() -> (i32, i32) {
    let t = POS.get().amount;
    (
        SMALL + ((view::WIDTH - SMALL) as f32 * t).round() as i32,
        BAR + ((view::HEIGHT - LIFT - BAR) as f32 * t).round() as i32,
    )
}
pub fn place(hwnd: HWND, area: RECT) {
    POS.set(Position {
        mid: area.left.midpoint(area.right),
        top: area.top + view::scale()(10),
        ..Default::default()
    });
    unsafe {
        KillTimer(hwnd, TIMER);
    }
    layout(hwnd);
}
pub fn expand(hwnd: HWND, open: bool) {
    let mut p = POS.get();
    if p.open == open {
        return;
    }
    unsafe {
        if open {
            view::animate(hwnd);
        }
        p.open = open;
        p.from = p.amount;
        p.start = GetTickCount64();
        POS.set(p);
        if !open && GetFocus() == ai::output(hwnd) {
            SetFocus(GetDlgItem(hwnd, EDIT_ID));
        }
        let mut motion = 1i32;
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut motion as *mut i32).cast(),
            0,
        );
        if motion == 0 || SetTimer(hwnd, TIMER, 15, None) == 0 {
            finish(hwnd);
        }
    }
}
fn finish(hwnd: HWND) {
    unsafe {
        KillTimer(hwnd, TIMER);
    }
    let mut p = POS.get();
    p.amount = if p.open { 1. } else { 0. };
    POS.set(p);
    layout(hwnd);
}
pub fn tick(hwnd: HWND) {
    let mut p = POS.get();
    let elapsed = unsafe { GetTickCount64() } - p.start;
    if elapsed >= SPEED {
        return finish(hwnd);
    }
    let t = elapsed as f32 / SPEED as f32;
    let end = if p.open { 1. } else { 0. };
    p.amount = end + (p.from - end) * (1. - t).powi(3);
    POS.set(p);
    layout(hwnd);
}
fn layout(hwnd: HWND) {
    let s = view::scale();
    let p = POS.get();
    let (w, h) = size();
    unsafe {
        let flags = SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOCOPYBITS;
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            p.mid - s(w) / 2,
            p.top,
            s(w),
            s(h),
            flags,
        );
        SetWindowPos(
            GetDlgItem(hwnd, EDIT_ID),
            null_mut(),
            s(64),
            s(17),
            s(w - 230),
            s(23),
            flags | SWP_NOZORDER,
        );
        let r = s(if h == BAR { BAR } else { 48 });
        let region = CreateRoundRectRgn(0, 0, s(w) + 1, s(h) + 1, r, r);
        if SetWindowRgn(hwnd, region, 0) == 0 {
            DeleteObject(region);
        }
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW | RDW_FRAME | RDW_ERASE,
        );
    }
}
