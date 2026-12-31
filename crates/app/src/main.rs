#![windows_subsystem = "windows"]

use moxni_core::{Command, Target, search};
use std::{
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW, SystemInformation::*},
        UI::{
            Controls::EM_SETLIMITTEXT, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

mod agent;
mod ai;
mod apps;
mod capture;
mod engine;
mod inspect;
mod island;
mod live;
mod overlay;
mod pet;
mod view;
mod vision;
mod voice;
const CLASS: *const u16 = w!("Moxni.Palette.1");
const TRAY: u32 = WM_APP + 1;
const REOPEN: u32 = WM_APP + 2;
const ROWS: usize = 4;
const EDIT_ID: i32 = 10;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn error(msg: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(msg).as_ptr(),
            w!("Moxni"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

fn input(hwnd: HWND) -> String {
    let mut text = [0u16; 1024];
    let len = unsafe { GetDlgItemTextW(hwnd, EDIT_ID, text.as_mut_ptr(), 1024) };
    String::from_utf16_lossy(&text[..len as usize])
}

fn results(hwnd: HWND) -> Vec<&'static Command> {
    search(&input(hwnd))
}

fn selected(hwnd: HWND) -> usize {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as usize }
}

fn select(hwnd: HWND, i: usize) {
    unsafe {
        view::animate(hwnd);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, i as isize);
        InvalidateRect(hwnd, null(), 0);
    }
}

fn execute(hwnd: HWND, index: usize) {
    if voice::active() {
        return;
    }
    if live::active() {
        return live::send(hwnd);
    }
    let line = input(hwnd);
    if live::setup(&line) {
        return live::start(hwnd, true);
    }
    if let Some(goal) = agent::command(&line) {
        return agent::start(hwnd, goal);
    }
    if let Some((vision, text)) = moxni_core::question(&line) {
        return ai::start(hwnd, vision, text);
    }
    if line.trim().is_empty() && !island::open() {
        island::expand(hwnd, true);
        return;
    }
    let Some(cmd) = results(hwnd).get(index).copied() else {
        if apps::opening(&line) {
            return apps::launch(hwnd, &line);
        }
        return ai::start(hwnd, false, line.trim());
    };
    launch_command(hwnd, cmd)
}

fn launch_command(hwnd: HWND, cmd: &Command) {
    // Never pass text from the edit box to the shell or search PATH.
    unsafe {
        let path = match cmd.target {
            Target::Inspect => return inspect::start(hwnd),
            Target::CopyScreen => {
                ShowWindow(hwnd, SW_HIDE);
                if let Some(a) = capture::cursor().and_then(capture::monitor) {
                    capture::copy(hwnd, a);
                } else {
                    error("Không xác định được màn hình.")
                }
                return;
            }
            Target::Uri(uri) => wide(uri),
            target => {
                let mut dir = [0u16; 512];
                let (n, name) = match target {
                    Target::System(name) => (GetSystemDirectoryW(dir.as_mut_ptr(), 512), name),
                    _ => (GetWindowsDirectoryW(dir.as_mut_ptr(), 512), "explorer.exe"),
                };
                if n == 0 || n >= 512 {
                    return error("Không tìm thấy thư mục Windows.");
                }
                let mut path = dir[..n as usize].to_vec();
                path.push(b'\\' as u16);
                path.extend(wide(name));
                path
            }
        };
        if !live::active() {
            ShowWindow(hwnd, SW_HIDE);
        }
        let result = ShellExecuteW(
            null_mut(),
            w!("open"),
            path.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
        if result as usize <= 32 {
            error(&format!(
                "Không mở được {}. Hãy kiểm tra ứng dụng trên máy.",
                cmd.title
            ));
        }
    }
}

fn reveal(hwnd: HWND) {
    present(hwnd, true)
}
fn present(hwnd: HWND, focus: bool) {
    pet::hide(hwnd);
    if live::active() {
        unsafe {
            SetForegroundWindow(hwnd);
            SetFocus(GetDlgItem(hwnd, EDIT_ID));
        }
        return;
    }
    inspect::stop(hwnd);
    agent::interrupt(hwnd);
    agent::remember(hwnd);
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut info);
        island::place(hwnd, info.rcWork);

        let edit = GetDlgItem(hwnd, EDIT_ID);
        if !ai::visible(hwnd) {
            SetWindowTextW(edit, w!(""));
        }
        select(hwnd, 0);
        ShowWindow(hwnd, if focus { SW_SHOW } else { SW_SHOWNOACTIVATE });
        island::expand(hwnd, ai::visible(hwnd));
        if focus {
            SetForegroundWindow(hwnd);
            SetFocus(edit);
        }
    }
}

fn notify(hwnd: HWND, op: u32) -> bool {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: GetClassLongPtrW(hwnd, GCLP_HICON) as HICON,
            ..Default::default()
        };
        let tip = wide("Moxni  •  Nhấp để mở");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(op, &data) != 0
    }
}

fn mic(hwnd: HWND) {
    if live::active() {
        live::microphone(hwnd)
    } else {
        unsafe {
            if GetForegroundWindow() != hwnd {
                reveal(hwnd);
            }
        }
        voice::toggle(hwnd)
    }
    unsafe {
        InvalidateRect(GetDlgItem(hwnd, EDIT_ID), null(), 1);
    }
    view::animate(hwnd);
}
fn menu(hwnd: HWND) {
    live::stop(hwnd);
    voice::cancel(hwnd);
    agent::interrupt(hwnd);
    inspect::stop(hwnd);
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, 1, w!("Mở Moxni"));
        AppendMenuW(menu, MF_STRING, 5, w!("Nói lệnh tiếng Việt"));
        AppendMenuW(menu, MF_STRING, 4, w!("Dừng AI và giải phóng VRAM"));
        AppendMenuW(
            menu,
            MF_STRING,
            3,
            w!("Kiểm tra phần tử   •   F7 hỏi AI, F8 chụp"),
        );
        AppendMenuW(menu, MF_STRING, 2, w!("Thoát"));
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        match choice {
            1 => reveal(hwnd),
            5 => mic(hwnd),
            4 => {
                ai::cancel();
                ai::clear(hwnd);
            }
            3 => inspect::start(hwnd),
            2 => {
                DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

// Win32 calls this on the UI thread. No borrowed state is held across callbacks.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_HOTKEY if wp == voice::HOTKEY as usize => mic(hwnd),
            WM_HOTKEY if wp == live::ESC as usize => live::stop(hwnd),
            live::EVENT => live::dispatch(hwnd, wp),
            WM_TIMER if wp == island::TIMER => island::tick(hwnd),
            WM_MOUSEACTIVATE => {
                agent::remember(hwnd);
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_TIMER if wp == view::TIMER => view::tick(hwnd),
            voice::DONE => {
                voice::finish(hwnd, wp);
                InvalidateRect(GetDlgItem(hwnd, EDIT_ID), null(), 1);
            }
            voice::DECODING => {
                InvalidateRect(GetDlgItem(hwnd, EDIT_ID), null(), 1);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_TIMER if wp == pet::RESTORE => pet::restore(hwnd),
            WM_SHOWWINDOW if wp == 0 && live::active() && agent::executing() => {
                KillTimer(hwnd, view::TIMER);
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_SHOWWINDOW if wp == 0 => {
                SetTimer(hwnd, pet::RESTORE, 200, None);
                live::stop(hwnd);
                KillTimer(hwnd, view::TIMER);
                voice::cancel(hwnd);
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            agent::UPDATE => agent::update(hwnd, wp),
            WM_HOTKEY if wp == agent::ESC as usize => agent::interrupt(hwnd),
            ai::DONE => ai::finish(hwnd, wp, lp != 0),
            ai::PARTIAL => ai::partial(hwnd, wp),
            WM_TIMER if wp == inspect::TIMER => inspect::tick(hwnd, false),
            WM_HOTKEY if wp == inspect::CANCEL => inspect::stop(hwnd),
            WM_HOTKEY if wp == inspect::COPY => inspect::tick(hwnd, true),
            WM_HOTKEY if wp == inspect::EXPLAIN => inspect::explain(hwnd),
            WM_PAINT => view::paint(hwnd),
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                let dc = wp as HDC;
                SetTextColor(dc, view::WHITE);
                let color = if lp as HWND == GetDlgItem(hwnd, EDIT_ID) {
                    view::BAR_COLOR
                } else {
                    view::FIELD
                };
                SetBkColor(dc, color);
                SetDCBrushColor(dc, color);
                return GetStockObject(DC_BRUSH) as _;
            }
            WM_COMMAND if wp & 0xffff == EDIT_ID as usize && wp >> 16 == EN_CHANGE as usize => {
                if live::active() {
                    if agent::active() {
                        agent::cancel(hwnd);
                        ai::clear(hwnd);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
                voice::cancel(hwnd);
                ai::clear(hwnd);
                island::expand(hwnd, !input(hwnd).is_empty());
                select(hwnd, 0)
            }
            WM_SETCURSOR if wp == hwnd as usize && lp as u16 == HTCLIENT as u16 => {
                let mut pt = POINT::default();
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                let s = view::scale();
                let w = island::size().0;
                let cursor = if pt.y < s(island::BAR) && (pt.x < s(59) || pt.x >= s(w - 160)) {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(null_mut(), cursor));
                return 1;
            }
            WM_LBUTTONUP => view::click(hwnd, lp as i16 as i32, (lp >> 16) as i16 as i32),
            WM_HOTKEY if wp == 1 => {
                if IsWindowVisible(hwnd) != 0 && GetForegroundWindow() == hwnd {
                    ShowWindow(hwnd, SW_HIDE);
                } else {
                    reveal(hwnd);
                }
            }
            REOPEN => reveal(hwnd),
            TRAY => match lp as u32 {
                WM_LBUTTONUP => reveal(hwnd),
                WM_RBUTTONUP => menu(hwnd),
                _ => {}
            },
            WM_ACTIVATE if wp & 0xffff == 0 => {
                voice::cancel(hwnd);
                if !live::active() && IsWindowVisible(hwnd) != 0 {
                    ShowWindow(hwnd, SW_HIDE);
                } else {
                    island::expand(hwnd, false);
                }
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
            }
            WM_DESTROY => {
                pet::shutdown();
                live::stop(hwnd);
                voice::cancel(hwnd);
                UnregisterHotKey(hwnd, voice::HOTKEY);
                agent::cancel(hwnd);
                ai::cancel();
                inspect::stop(hwnd);
                UnregisterHotKey(hwnd, 1);
                notify(hwnd, NIM_DELETE);
                PostQuitMessage(0);
            }
            id if id != 0 && TASKBAR.get() == Some(&id) => {
                notify(hwnd, NIM_ADD);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}

fn key(hwnd: HWND, vk: u16) -> bool {
    if live::active() {
        match vk {
            VK_ESCAPE => live::stop(hwnd),
            VK_RETURN => live::send(hwnd),
            _ => return false,
        }
        return true;
    }
    if voice::active() {
        match vk {
            VK_ESCAPE => voice::cancel(hwnd),
            VK_RETURN => voice::toggle(hwnd),
            _ => return false,
        }
        return true;
    }
    match vk {
        VK_ESCAPE => unsafe {
            if ai::visible(hwnd) {
                ai::clear(hwnd);
                SetFocus(GetDlgItem(hwnd, EDIT_ID));
                InvalidateRect(hwnd, null(), 0);
                return true;
            }
            if island::open() {
                SetWindowTextW(GetDlgItem(hwnd, EDIT_ID), w!(""));
                island::expand(hwnd, false);
            } else {
                ShowWindow(hwnd, SW_HIDE);
            }
        },
        VK_RETURN => execute(hwnd, selected(hwnd)),
        VK_UP | VK_DOWN => {
            island::expand(hwnd, true);
            let n = results(hwnd).len();
            if n > 0 {
                select(
                    hwnd,
                    (selected(hwnd) + if vk == VK_UP { n - 1 } else { 1 }) % n,
                );
            }
        }
        _ => return false,
    }
    true
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let previous = FindWindowW(CLASS, null());
        if !previous.is_null() {
            PostMessageW(previous, REOPEN, 0, 0);
            return;
        }
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let instance = GetModuleHandleW(null());
        let token = view::init();
        let icon = pet::icon();
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: CLASS,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        TASKBAR.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
        if RegisterClassW(&class) == 0 {
            return error("Không đăng ký được cửa sổ.");
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Moxni"),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return error("Không tạo được cửa sổ.");
        }
        let s = view::scale();
        let edit = CreateWindowExW(
            0,
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
            s(65),
            s(86),
            s(414),
            s(26),
            hwnd,
            EDIT_ID as HMENU,
            instance,
            null(),
        );
        if edit.is_null() {
            return error("Không tạo được ô nhập lệnh.");
        }
        let font = view::font(16, 400);
        SendMessageW(edit, WM_SETFONT, font as usize, 1);
        let answer = CreateWindowExW(
            0,
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32,
            s(32),
            s(182 - island::LIFT),
            s(504),
            s(172),
            hwnd,
            ai::OUTPUT as HMENU,
            instance,
            null(),
        );
        if answer.is_null() {
            return error("Không tạo được vùng trả lời.");
        }
        let answer_font = view::font(16, 400);
        SendMessageW(answer, WM_SETFONT, answer_font as usize, 1);
        SendMessageW(edit, EM_SETLIMITTEXT, 1023, 0);
        SetWindowSubclass(edit, Some(view::edit_proc), 1, font as usize);
        if !notify(hwnd, NIM_ADD) {
            return error("Không thêm được biểu tượng vào khay hệ thống.");
        }
        let shortcut = if RegisterHotKey(hwnd, 1, MOD_ALT | MOD_NOREPEAT, VK_SPACE as u32) != 0 {
            "Alt + Space"
        } else if RegisterHotKey(
            hwnd,
            1,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_SPACE as u32,
        ) != 0
        {
            "Ctrl + Alt + Space"
        } else {
            "Khay hệ thống"
        };
        view::SHORTCUT.set(shortcut).ok();
        let voice_key = if RegisterHotKey(
            hwnd,
            voice::HOTKEY,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            VK_SPACE as u32,
        ) != 0
        {
            "Ctrl Shift Space"
        } else {
            "F6"
        };
        voice::SHORTCUT.set(voice_key).ok();
        if !pet::start(hwnd, instance, icon) {
            present(hwnd, false);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN
                && matches!(msg.wParam as u16, VK_F6 | VK_F9)
                && (msg.hwnd == edit || msg.hwnd == answer)
            {
                if msg.lParam & (1 << 30) == 0 {
                    if msg.wParam == VK_F9 as usize {
                        live::prepare(hwnd)
                    } else {
                        mic(hwnd)
                    }
                }
                continue;
            }
            if (msg.hwnd == answer || msg.hwnd == edit)
                && msg.message == WM_KEYDOWN
                && msg.wParam == VK_RETURN as usize
                && GetKeyState(VK_CONTROL as i32) < 0
                && agent::active()
            {
                if msg.lParam & (1 << 30) == 0 {
                    agent::approve(hwnd);
                }
                continue;
            }
            if msg.hwnd == answer && msg.message == WM_KEYDOWN && msg.wParam == VK_ESCAPE as usize {
                key(hwnd, VK_ESCAPE);
                continue;
            }
            if msg.hwnd == edit
                && msg.message == WM_KEYDOWN
                && msg.wParam == VK_RETURN as usize
                && msg.lParam & (1 << 30) != 0
            {
                continue;
            }
            if msg.hwnd == edit && msg.message == WM_KEYDOWN && key(hwnd, msg.wParam as u16) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        DeleteObject(font);
        DeleteObject(answer_font);
        DestroyIcon(icon);
        view::shutdown(token);
        if com >= 0 {
            CoUninitialize();
        }
    }
}
