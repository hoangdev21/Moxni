use super::*;
unsafe extern "system" fn fixture_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_COMMAND && wp == 103 {
            SetWindowTextW(GetDlgItem(h, 104), w!("Đã xem"));
            SetWindowTextW(GetDlgItem(h, 103), w!("Tiếp"));
            return 0;
        }
        if msg == WM_COMMAND && wp == 105 {
            if GetWindowTextLengthW(GetDlgItem(h, 105)) == 2 {
                SetWindowTextW(GetDlgItem(h, 104), w!("Đã mở"));
                SetWindowTextW(GetDlgItem(h, 105), w!("Tiếp theo"));
            } else {
                SetWindowTextW(GetDlgItem(h, 104), w!("Hoàn tất"));
            }
            return 0;
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}

#[test]
#[ignore = "interactive, moves mouse and types in a private test window"]
fn form() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(null());
        let old = capture::cursor().unwrap();
        let cls = WNDCLASSW {
            lpszClassName: w!("Moxni.Agent.Fixture"),
            hInstance: inst,
            lpfnWndProc: Some(fixture_proc),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&cls), 0);
        let h = CreateWindowExW(
            WS_EX_TOPMOST,
            cls.lpszClassName,
            w!("Moxni • Kiểm thử"),
            WS_POPUP | WS_VISIBLE | WS_BORDER,
            120,
            120,
            420,
            250,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        assert!(!h.is_null());
        let child = |class, title, style, y, id| {
            let ctl = CreateWindowExW(
                0,
                class,
                title,
                style | WS_VISIBLE | WS_CHILD,
                20,
                y,
                340,
                32,
                h,
                id as HMENU,
                inst,
                null(),
            );
            assert!(!ctl.is_null());
            ctl
        };
        child(w!("STATIC"), w!("Tên"), 0, 10, 100);
        let edit = child(w!("EDIT"), w!(""), WS_BORDER | WS_TABSTOP, 46, 101);
        let checkbox = child(
            w!("BUTTON"),
            w!("Ghi nhớ"),
            BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
            88,
            102,
        );
        child(w!("BUTTON"), w!("Xem"), WS_TABSTOP, 130, 103);
        child(w!("STATIC"), w!("Chưa xem"), 0, 168, 104);
        child(w!("BUTTON"), w!("Mở"), WS_TABSTOP, 204, 105);
        SetForegroundWindow(h);
        SetFocus(edit);
        UpdateWindow(h);
        // Activate only a verified blank part of our own topmost fixture.
        if GetForegroundWindow() != h {
            let blank = POINT { x: 510, y: 146 };
            if WindowFromPoint(blank) == h
                && GetAsyncKeyState(VK_LBUTTON as i32) >= 0
                && SetCursorPos(blank.x, blank.y) != 0
                && WindowFromPoint(blank) == h
            {
                let events = [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP].map(|flags| INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: flags,
                            ..Default::default()
                        },
                    },
                });
                SendInput(2, events.as_ptr(), size_of::<INPUT>() as _);
            }
        }
        let mut pid = 0;
        let target = TargetWindow {
            handle: h as usize,
            thread: GetWindowThreadProcessId(h, &mut pid),
            pid,
        };
        let id = 12345;
        *STATE.lock().unwrap() = Some(Session {
            id,
            hotkey: false,
            result: None,
        });
        let task = std::thread::spawn(move || {
            assert!(CoInitializeEx(null(), COINIT_MULTITHREADED as u32) >= 0);
            let result = (|| {
                for (step, action) in [
                    serde_json::json!({"action":"click","id":0}),
                    serde_json::json!({"action":"type","id":0,"text":"Xin chào"}),
                    serde_json::json!({"action":"click","id":1}),
                    serde_json::json!({"action":"click","id":2}),
                    serde_json::json!({"action":"click","id":3}),
                    serde_json::json!({"action":"click","id":3}),
                ]
                .iter()
                .enumerate()
                {
                    if step == 0 && desktop::Desktop::open(target)?.focused(0) {
                        continue;
                    }
                    desktop::Desktop::open(target)?.act(id, step + 1, action)?;
                }
                Ok::<_, &'static str>(6)
            })();
            CoUninitialize();
            result
        });
        let start = Instant::now();
        while !task.is_finished() && start.elapsed() < Duration::from_secs(12) {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        STATE.lock().unwrap().take();
        let mut buf = [0u16; 64];
        let count = GetWindowTextW(edit, buf.as_mut_ptr(), 64);
        let result = String::from_utf16_lossy(&buf[..count as usize]);
        let checked = SendMessageW(checkbox, BM_GETCHECK, 0, 0);
        if task.is_finished()
            && GetForegroundWindow() == h
            && capture::cursor().is_some_and(|p| p.x == 311 && p.y == 341)
        {
            SetCursorPos(old.x, old.y);
        }
        let mut status = [0u16; 32];
        let len = GetDlgItemTextW(h, 104, status.as_mut_ptr(), 32);
        DestroyWindow(h);

        assert!(task.is_finished());
        assert_eq!(task.join().unwrap(), Ok(6));
        assert_eq!(
            String::from_utf16_lossy(&status[..len as usize]),
            "Hoàn tất"
        );
        assert_eq!(result, "Xin chào");
        assert_eq!(checked, 1);
    }
}

#[test]
fn plain_requests() {
    assert_eq!(command("Tôi muốn bấm nút Xem"), Some("bấm nút Xem"));
    assert_eq!(command("Bấm nút nào?"), None);
    assert_eq!(command("agent list"), Some("list"));
    assert_eq!(
        command("hãy giúp tôi nhập An vào Tên"),
        Some("nhập An vào Tên")
    );
    assert_eq!(command("mở Excel"), Some("mở Excel"));
    assert!(command("mở Excel, tạo bảng lớp 23CNTT2 gồm STT, MSSV, Họ tên").is_some());
}
