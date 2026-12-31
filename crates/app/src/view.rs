use super::*;

pub static SHORTCUT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
pub const BAR_COLOR: u32 = 0x1a1210;
pub const FIELD: u32 = 0x30231e;
pub const WHITE: u32 = 0xfffaf5;
pub fn scale() -> impl Fn(i32) -> i32 {
    let dpi = unsafe { GetDpiForSystem() } as i32;
    move |x| (x * dpi + 48) / 96
}

pub fn font(size: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -scale()(size),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY as _,
            0,
            w!("Segoe UI"),
        )
    }
}

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use windows_sys::Win32::Graphics::GdiPlus as gp;
pub const WIDTH: i32 = 568;
pub const HEIGHT: i32 = 420;
pub const TIMER: usize = 94;
static START: AtomicU64 = AtomicU64::new(0);
const INK: u32 = 0xf5faff;
const DIM: u32 = 0xa6afc5;
const ACCENT: u32 = 0xffaa57;
const SKY: u32 = 0xa8b2ff;
const PANEL: u32 = 0x1e2330;

pub fn init() -> usize {
    unsafe {
        let mut token = 0;
        gp::GdiplusStartup(
            &mut token,
            &gp::GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            },
            null_mut(),
        );
        token
    }
}
pub fn shutdown(token: usize) {
    unsafe {
        if token != 0 {
            gp::GdiplusShutdown(token)
        }
    }
}
pub fn animate(hwnd: HWND) {
    unsafe {
        START.store(GetTickCount64(), Relaxed);
        SetTimer(hwnd, TIMER, 33, None);
    }
}
pub fn tick(hwnd: HWND) {
    unsafe {
        if !live::active()
            && !voice::active()
            && (!island::open() || !live::setup(&input(hwnd)) || ai::visible(hwnd))
            && GetTickCount64() - START.load(Relaxed) > 320
        {
            KillTimer(hwnd, TIMER);
        } else if live::active() && ai::visible(hwnd) {
            SetTimer(hwnd, TIMER, 200, None);
        } else if live::info().is_some_and(|i| !i.mic) {
            SetTimer(hwnd, TIMER, 100, None);
        }
        InvalidateRect(hwnd, null(), 0);
    }
}
pub fn click(hwnd: HWND, x: i32, y: i32) {
    let s = scale();
    let inside = |a, b, w, h| (s(a)..s(a + w)).contains(&x) && (s(b)..s(b + h)).contains(&y);
    let (w, _) = island::size();
    if y < s(island::BAR) {
        if inside(w - 160, 6, 44, 44) {
            return mic(hwnd);
        }
        if inside(w - 116, 6, 77, 44) {
            let line = input(hwnd);
            if live::setup(&line) && !live::active() {
                island::expand(hwnd, true);
                return;
            }
            if live::active() || line.is_empty() {
                return live::prepare(hwnd);
            }
            return execute(hwnd, selected(hwnd));
        }
        unsafe {
            SetFocus(GetDlgItem(hwnd, EDIT_ID));
        }
        if x < s(59) && !live::active() && !voice::active() {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            return;
        }
        if x >= s(w - 39) || x < s(59) {
            island::expand(hwnd, !island::open())
        }
        return;
    }
    if !island::open() {
        return;
    }
    let y = y + s(island::LIFT);
    let inside = |a, b, w, h| (s(a)..s(a + w)).contains(&x) && (s(b)..s(b + h)).contains(&y);
    if agent::ready() && inside(406, 377, 140, 40) {
        return agent::approve(hwnd);
    }
    let line = input(hwnd);
    if live::active() || voice::active() || ai::visible(hwnd) {
        return;
    }
    if live::setup(&line) {
        if inside(88, 304, 192, 44) {
            live::start(hwnd, true)
        }
        if inside(288, 304, 192, 44) {
            live::start(hwnd, false)
        }
    } else if agent::command(&line).is_none() && moxni_core::question(&line).is_none() {
        for n in 0..ROWS {
            if inside(20, 170 + n as i32 * 48, 528, 46) {
                execute(hwnd, selected(hwnd) / ROWS * ROWS + n);
                return;
            }
        }
    }
}
fn mix(a: u32, b: u32, t: u32) -> u32 {
    let channel = |i: u32| ((((a >> i) & 255) * (100 - t) + ((b >> i) & 255) * t) / 100) << i;
    channel(16) | channel(8) | channel(0)
}
pub fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let screen = BeginPaint(hwnd, &mut ps);
        let s = scale();
        let (w, h) = island::size();
        let (width, height) = (s(w), s(h));
        let shift = std::cell::Cell::new(0);
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let prev = SelectObject(dc, bitmap);
        let small = font(14, 400);
        let caps = font(13, 650);
        let normal = font(16, 500);
        let bold = font(16, 650);
        let title = font(23, 700);
        let glyph = CreateFontW(
            -s(17),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY as _,
            0,
            w!("Segoe MDL2 Assets"),
        );
        let old = SelectObject(dc, small);
        SetBkMode(dc, TRANSPARENT as _);
        let mut g = null_mut();
        gp::GdipCreateFromHDC(dc, &mut g);
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
        let block = |x, y, w, h, r, a: u32| {
            let (x, y, w, h, d) = (s(x), s(y - shift.get()), s(w), s(h), s(2 * r));
            let mut path = null_mut();
            gp::GdipCreatePath(gp::FillModeAlternate, &mut path);
            if d == 0 {
                gp::GdipAddPathRectangleI(path, x, y, w, h);
            } else {
                for (l, t, angle) in [
                    (x, y, 180.),
                    (x + w - d, y, 270.),
                    (x + w - d, y + h - d, 0.),
                    (x, y + h - d, 90.),
                ] {
                    gp::GdipAddPathArcI(path, l, t, d, d, angle, 90.);
                }
                gp::GdipClosePathFigure(path);
            }
            let mut brush = null_mut();
            gp::GdipCreateSolidFill(0xff000000 | a, &mut brush);
            gp::GdipFillPath(g, brush.cast(), path);
            gp::GdipDeleteBrush(brush.cast());
            gp::GdipDeletePath(path);
        };

        let label = |x, y, w, h, text: &str, f, c: u32, align| {
            let mut rect = RECT {
                left: s(x),
                top: s(y - shift.get()),
                right: s(x + w),
                bottom: s(y + h - shift.get()),
            };
            SelectObject(dc, f);
            SetTextColor(dc, c.swap_bytes() >> 8);
            DrawTextW(
                dc,
                wide(text).as_ptr(),
                -1,
                &mut rect,
                align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        };
        let now = GetTickCount64();
        let phase = (now % 60000) as f32 * 0.006;

        let line = input(hwnd);
        let info = live::info();
        let live = info.is_some();
        let muted = info.as_ref().is_some_and(|i| !i.mic);
        let speaking = voice::active();
        let setup = !live && !speaking && live::setup(&line) && !ai::visible(hwnd);
        let wave = |y: i32, power: f32| {
            for i in 0..51 {
                let k = i as f32 - 25.;
                let env = 1. - (k / 26.).powi(2);
                let v = ((k * 0.42 + phase).sin() + 0.54 * (k * 0.86 - phase * 1.6).cos()).abs();
                let h = 2 + (power * env * v * 17.) as i32;
                let color = ACCENT;
                block(82 + i * 8, y - h, 4, h * 2, 2, color);
            }
        };
        let bg = 0x10121a;
        let radius = if h == island::BAR { 27 } else { 23 };
        block(0, 0, w, h, 0, 0x47414b);
        block(1, 1, w - 2, h - 2, radius, bg);
        let power = if speaking {
            voice::audio::LEVEL.load(Relaxed)
        } else {
            info.as_ref().map_or(0, |i| i.level)
        };
        let listening = speaking || live && !muted;
        if listening {
            for n in 0..7 {
                let v = (phase * 1.7 + n as f32 * 1.9).sin().abs();
                let half = 2 + ((3. + power as f32 * 0.11) * v) as i32;
                block(17 + n * 5, 28 - half, 3, 2 * half, 1, ACCENT);
            }
        } else {
            pet::avatar(g, 12, 7);
        }
        block(58, 17, 1, 22, 0, 0x303443);
        let mic_x = w - 156;
        let mic_on = if speaking { 0xff99ac } else { ACCENT };
        block(
            mic_x,
            10,
            36,
            36,
            18,
            if listening { mic_on } else { 0x232933 },
        );
        label(
            mic_x,
            10,
            36,
            36,
            if speaking {
                "\u{e71a}"
            } else if muted {
                "\u{e74f}"
            } else {
                "\u{e720}"
            },
            glyph,
            if listening { bg } else { ACCENT },
            DT_CENTER,
        );
        if live {
            block(w - 112, 10, 70, 36, 18, 0x4b202f);
            block(w - 101, 24, 8, 8, 2, 0xff93ac);
            label(w - 89, 10, 44, 36, "Dừng", caps, 0xffb4c1, DT_CENTER);
        } else if !line.is_empty() && !setup && !speaking {
            block(w - 112, 10, 70, 36, 18, ACCENT);
            label(w - 112, 10, 70, 36, "Enter", caps, bg, DT_CENTER);
        } else {
            block(w - 112, 10, 70, 36, 18, ACCENT);
            block(w - 99, 25, 6, 6, 3, bg);
            label(w - 91, 10, 43, 36, "Live", bold, bg, DT_CENTER);
        }
        label(
            w - 41,
            8,
            36,
            40,
            if island::open() {
                "\u{e70e}"
            } else {
                "\u{e70d}"
            },
            glyph,
            DIM,
            DT_CENTER,
        );
        if h > island::BAR {
            shift.set(island::LIFT);
            block(22, 126, 524, 1, 0, 0x282c39);

            block(22, 375, 524, 1, 0, 0x303443);
            let mut hint = "↑ ↓   Chọn       Enter   Mở       Esc   Thu gọn";
            let mut right = SHORTCUT.get().copied().unwrap_or_default().to_owned();
            let is_agent = agent::command(&line).is_some();
            let question = moxni_core::question(&line);
            if setup {
                wave(183, 1.);
                label(20, 220, 528, 38, "Moxni Live", title, INK, DT_CENTER);
                label(
                    20,
                    258,
                    528,
                    26,
                    "Hỏi AI hoặc giao việc. Duyệt trước khi bấm và nhập.",
                    normal,
                    DIM,
                    DT_CENTER,
                );
                block(88, 304, 192, 44, 15, ACCENT);
                block(288, 304, 192, 44, 15, 0x32384d);
                label(
                    88,
                    304,
                    192,
                    44,
                    "Mic + màn hình",
                    bold,
                    0x101928,
                    DT_CENTER,
                );
                label(288, 304, 192, 44, "Chỉ màn hình", bold, INK, DT_CENTER);
                hint = "Enter   Bắt đầu với micro";
                right = "Esc   Thu gọn".into();
            } else if let Some(i) = &info {
                let status = if !i.fresh {
                    "Chờ ảnh"
                } else if !i.status.is_empty() {
                    i.status
                } else if ai::active() {
                    "Đang trả lời"
                } else if muted {
                    "Tắt mic"
                } else {
                    "Sẵn sàng"
                };
                block(24, 147, 8, 8, 4, if i.fresh { ACCENT } else { 0xffba89 });
                label(
                    40,
                    130,
                    166,
                    40,
                    &format!("{:02}:{:02}   {}", i.seconds / 60, i.seconds % 60, status),
                    caps,
                    ACCENT,
                    0,
                );
                label(208, 130, 333, 40, &i.last, small, DIM, DT_RIGHT);
                hint = if agent::ready() {
                    "Ctrl + Enter   Chạy     Esc   Dừng Live"
                } else {
                    "Màn hình đang chia sẻ    •    F6   Bật / tắt mic"
                };
                right = "Esc   Dừng Live".into();
                if !ai::visible(hwnd) {
                    wave(
                        231,
                        if muted {
                            0.14
                        } else {
                            0.22 + i.level as f32 / 85.
                        },
                    );
                    label(
                        20,
                        280,
                        528,
                        32,
                        if muted {
                            "Gõ câu hỏi về màn hình"
                        } else {
                            "Nói hoặc gõ câu hỏi về màn hình"
                        },
                        bold,
                        INK,
                        DT_CENTER,
                    );
                    label(
                        20,
                        313,
                        528,
                        26,
                        "Hỏi về màn hình hoặc yêu cầu “Bấm nút Tiếp tục”",
                        normal,
                        DIM,
                        DT_CENTER,
                    );
                }
            } else if speaking {
                wave(220, 1.);
                label(
                    20,
                    272,
                    528,
                    40,
                    if voice::decoding() {
                        "Đang nhận diện…"
                    } else {
                        "Đang nghe…"
                    },
                    title,
                    INK,
                    DT_CENTER,
                );
                hint = "F6   Kết thúc câu       Esc   Hủy";
                right = "Whisper  •  VI".into();
            } else if is_agent || question.is_some() || ai::visible(hwnd) {
                let vision = question.is_some_and(|v| v.0);
                label(
                    24,
                    130,
                    520,
                    40,
                    if is_agent {
                        "AGENT"
                    } else if vision {
                        "VISION"
                    } else {
                        "MOXNI AI"
                    },
                    caps,
                    ACCENT,
                    0,
                );
                if !ai::visible(hwnd) {
                    label(
                        24,
                        196,
                        520,
                        38,
                        if is_agent {
                            "Xem trước kế hoạch"
                        } else if vision {
                            "Hỏi về màn hình"
                        } else {
                            "Trò chuyện với AI"
                        },
                        title,
                        INK,
                        0,
                    );
                    label(
                        24,
                        240,
                        520,
                        30,
                        if is_agent {
                            "Enter để xem kế hoạch • Ctrl + Enter để thực hiện"
                        } else if vision {
                            "Enter sẽ chụp màn hình chứa con trỏ."
                        } else {
                            "Gõ câu hỏi rồi nhấn Enter."
                        },
                        normal,
                        DIM,
                        0,
                    );
                }
                hint = if agent::ready() {
                    "Ctrl + Enter   Chạy kế hoạch       Esc   Hủy"
                } else if ai::active() || agent::active() {
                    "Esc   Hủy yêu cầu"
                } else if ai::visible(hwnd) {
                    "Esc   Đóng kết quả"
                } else {
                    "Enter   Gửi       Esc   Ẩn"
                };
            } else {
                let list = results(hwnd);
                let pos = selected(hwnd);
                let start = pos / ROWS * ROWS;
                label(
                    25,
                    131,
                    370,
                    38,
                    if line.is_empty() {
                        "LỆNH NHANH"
                    } else {
                        "KẾT QUẢ"
                    },
                    caps,
                    DIM,
                    0,
                );
                label(
                    406,
                    131,
                    134,
                    38,
                    &format!("{}  /  {}", (pos + 1).min(list.len()), list.len()),
                    small,
                    DIM,
                    DT_RIGHT,
                );
                if list.is_empty() {
                    label(
                        20,
                        205,
                        528,
                        36,
                        if apps::opening(&line) {
                            "Tìm ứng dụng đã cài"
                        } else {
                            "Hỏi Moxni AI"
                        },
                        bold,
                        INK,
                        DT_CENTER,
                    );
                    label(
                        20,
                        242,
                        528,
                        32,
                        if apps::opening(&line) {
                            "Enter   Tìm trong Start Menu"
                        } else {
                            "Enter   Gửi câu hỏi cho AI trên máy"
                        },
                        normal,
                        DIM,
                        DT_CENTER,
                    );
                }
                for (i, cmd) in list.iter().enumerate().skip(start).take(ROWS) {
                    let y = 170 + (i - start) as i32 * 48;
                    let active = i == pos;
                    if active {
                        block(20, y, 528, 46, 13, 0x362921);
                        block(20, y + 13, 3, 20, 1, ACCENT);
                    }
                    let (symbol, color, kind) = match cmd.target {
                        Target::System("calc.exe") => ("\u{e8ef}", ACCENT, "Ứng dụng"),
                        Target::System("notepad.exe") => ("\u{e70b}", SKY, "Ứng dụng"),
                        Target::Explorer => ("\u{e838}", 0xffcc89, "Ứng dụng"),
                        Target::Uri("ms-screenclip:") => ("\u{e8c6}", ACCENT, "Công cụ"),
                        Target::Uri(_) => ("\u{e713}", 0xe4b1fa, "Cài đặt"),
                        Target::System(_) => ("\u{e71d}", SKY, "Ứng dụng"),
                        _ => ("\u{e7f4}", ACCENT, "Moxni"),
                    };
                    block(33, y + 7, 32, 32, 10, mix(0x171a29, color, 15));
                    label(33, y + 7, 32, 32, symbol, glyph, color, DT_CENTER);
                    label(
                        79,
                        y,
                        302,
                        46,
                        cmd.title,
                        if active { bold } else { normal },
                        INK,
                        0,
                    );
                    label(382, y, 119, 46, kind, small, DIM, DT_RIGHT);
                    label(
                        507,
                        y,
                        34,
                        46,
                        if active { "\u{e751}" } else { "\u{e76c}" },
                        glyph,
                        if active { ACCENT } else { 0x626b83 },
                        DT_CENTER,
                    );
                }
            }
            if ai::visible(hwnd) {
                block(20, 170, 528, 196, 14, PANEL)
            }
            label(25, 375, 381, 43, hint, small, DIM, 0);
            if agent::ready() {
                block(406, 381, 140, 30, 12, ACCENT);
                label(406, 381, 140, 30, "Chạy kế hoạch", caps, bg, DT_CENTER);
            } else {
                label(406, 375, 135, 43, &right, caps, ACCENT, DT_RIGHT);
            }
        }
        gp::GdipDeleteGraphics(g);
        BitBlt(screen, 0, 0, width, height, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        SelectObject(dc, prev);
        for obj in [small, caps, normal, bold, title, glyph, bitmap] {
            DeleteObject(obj);
        }
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
    }
}

// Classic Win32 EDIT can omit its cue banner without a themed manifest.
pub unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    font: usize,
) -> LRESULT {
    unsafe {
        let result = DefSubclassProc(hwnd, msg, wp, lp);
        if matches!(msg, WM_PAINT | WM_PRINTCLIENT) && GetWindowTextLengthW(hwnd) == 0 {
            let dc = if msg == WM_PAINT {
                GetDC(hwnd)
            } else {
                wp as HDC
            };
            if !dc.is_null() {
                let saved = SaveDC(dc);
                let mut r = RECT::default();
                GetClientRect(hwnd, &mut r);
                r.left += scale()(6);
                SelectObject(dc, font as HFONT);
                SetBkMode(dc, TRANSPARENT as _);
                SetTextColor(dc, 0xb7a696);
                let hint = if voice::decoding() {
                    w!("Đang nhận diện…")
                } else if voice::active() {
                    w!("Đang nghe…")
                } else if live::active() {
                    w!("Hỏi về màn hình…")
                } else {
                    w!("Hỏi AI hoặc giao việc…")
                };
                DrawTextW(dc, hint, -1, &mut r, DT_VCENTER | DT_SINGLELINE);
                RestoreDC(dc, saved);
                if msg == WM_PAINT {
                    ReleaseDC(hwnd, dc);
                }
            }
        }
        result
    }
}
