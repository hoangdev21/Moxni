//! One screenshot, scaled directly into a bottom-up 24-bit DIB in RAM.
//! The BMP layout is accepted by llama.cpp's mtmd image decoder.
use super::*;
use capture::Area;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;

fn dimensions(area: Area) -> Option<(i32, i32)> {
    let (w, h) = (area.width(), area.height());
    if w <= 0 || h <= 0 {
        return None;
    }
    let scale = 1440.0_f64.min(w.max(h) as f64) / w.max(h) as f64;
    Some((
        ((w as f64 * scale).round() as i32).max(1),
        ((h as f64 * scale).round() as i32).max(1),
    ))
}

fn bmp(w: i32, h: i32) -> Vec<u8> {
    let len = (w * 3 + 3) & !3;
    let size = 54 + len * h;
    let mut b = vec![0u8; size as usize];
    b[0..2].copy_from_slice(b"BM");
    for (i, n) in [
        (2, size),
        (10, 54),
        (14, 40),
        (18, w),
        (22, h),
        (34, size - 54),
    ] {
        b[i..i + 4].copy_from_slice(&n.to_le_bytes());
    }
    b[26] = 1;
    b[28] = 24;
    b
}

pub fn snapshot(a: Area) -> Option<Vec<u8>> {
    let (w, h) = dimensions(a)?;
    unsafe {
        if DwmFlush() < 0 {
            return None;
        }
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(screen);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 24;
        let mut bits = null_mut();
        let image = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut out = None;
        if !dc.is_null() && !image.is_null() && !bits.is_null() {
            let old = SelectObject(dc, image);
            if !old.is_null() {
                SetStretchBltMode(dc, HALFTONE);
                SetBrushOrgEx(dc, 0, 0, null_mut());
                if StretchBlt(
                    dc,
                    0,
                    0,
                    w,
                    h,
                    screen,
                    a.0,
                    a.1,
                    a.width(),
                    a.height(),
                    SRCCOPY | CAPTUREBLT,
                ) != 0
                    && GdiFlush() != 0
                {
                    let mut bytes = bmp(w, h);
                    std::ptr::copy_nonoverlapping(
                        bits.cast::<u8>(),
                        bytes.as_mut_ptr().add(54),
                        bytes.len() - 54,
                    );
                    out = Some(bytes);
                }
                SelectObject(dc, old);
            }
        }
        if !image.is_null() {
            DeleteObject(image);
        }
        if !dc.is_null() {
            DeleteDC(dc);
        }
        ReleaseDC(null_mut(), screen);
        out
    }
}

#[cfg(test)]
pub(crate) fn fixture_image(label: &str) -> Vec<u8> {
    let mut fixture = bmp(1440, 810);
    unsafe {
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
        info.bmiHeader.biWidth = 1440;
        info.bmiHeader.biHeight = 810;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 24;
        let dc = CreateCompatibleDC(null_mut());
        let mut ptr = null_mut();
        let surface = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        assert!(!ptr.is_null() && !dc.is_null());
        let old = SelectObject(dc, surface);
        let font = view::font(42, 600);
        let prev = SelectObject(dc, font);
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 1440,
            bottom: 810,
        };
        FillRect(dc, &r, GetStockObject(WHITE_BRUSH));
        DrawTextW(
            dc,
            wide(label).as_ptr(),
            -1,
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        GdiFlush();
        std::ptr::copy_nonoverlapping(
            ptr.cast::<u8>(),
            fixture.as_mut_ptr().add(54),
            fixture.len() - 54,
        );
        SelectObject(dc, old);
        SelectObject(dc, prev);
        DeleteObject(surface);
        DeleteObject(font);
        DeleteDC(dc);
    }
    fixture
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout() {
        assert_eq!(dimensions(Area(-3840, 0, 0, 2160)), Some((1440, 810)));
        assert_eq!(dimensions(Area(0, 0, 1080, 1920)), Some((810, 1440)));
        assert_eq!(dimensions(Area(0, 0, 0, 0)), None);
        assert_eq!(bmp(3, 5).len(), 54 + 12 * 5);
    }
    #[test]
    #[ignore = "requires interactive desktop"]
    fn capture_in_ram() {
        let data = snapshot(Area(0, 0, 101, 57)).unwrap();
        assert_eq!(&data[0..2], b"BM");
        assert_eq!(data.len(), 54 + 304 * 57);
    }
    #[test]
    #[ignore = "requires local Moxni CUDA runtime and GGUF files"]
    fn cuda_text_and_image() {
        let mut image = bmp(448, 448);
        for pixel in image[54..].as_chunks_mut::<3>().0 {
            pixel[2] = 255;
        }
        let now = std::time::Instant::now();
        let text = engine::ask(0, "Reply with only the result of 17 + 25.", None, |_| {});
        println!("Text {:?} {text:?}", now.elapsed());
        let now = std::time::Instant::now();
        let warm = engine::ask(0, "Tính 23 + 19. Chỉ trả lời bằng số.", None, |_| {});
        println!("Warm {:?} {warm:?}", now.elapsed());
        let now = std::time::Instant::now();
        let color = engine::ask(
            0,
            "Which color fills the image? Reply in English with one word.",
            Some(image),
            |_| {},
        );
        println!("Vision {:?} {color:?}", now.elapsed());
        // A local GDI fixture exercises the full-size image path without
        // exposing the user's desktop to the model during testing.
        let fixture = fixture_image("MOXNI 7285");
        let now = std::time::Instant::now();
        let digits = engine::ask(
            0,
            "Đọc bốn chữ số trong ảnh, chỉ trả lời bằng số.",
            Some(fixture.clone()),
            |_| {},
        );
        println!("Vision 1440x810 {:?} {digits:?}", now.elapsed());
        let now = std::time::Instant::now();
        let mut partial = false;
        let answer = engine::live_answer(
            0,
            "Đọc 4 chữ số trên ảnh và nhắc lại mã tôi đã nói trước đó.",
            fixture,
            &[("Mã của tôi là 3159".into(), "Đã ghi nhận.".into())],
            |_| partial = true,
        );
        println!("Live {:?} {answer:?}", now.elapsed());
        let _ = std::process::Command::new("nvidia-smi")
            .args(["--query-gpu=name,memory.used", "--format=csv"])
            .status();
        engine::stop();
        let answer = answer.unwrap();
        assert!(partial && answer.contains("7285") && answer.contains("3159"));
        assert!(text.unwrap().contains("42"));
        assert!(warm.unwrap().contains("42"));
        assert!(color.unwrap().to_ascii_lowercase().contains("red"));
        assert!(digits.unwrap().contains("7285"));
    }
}
