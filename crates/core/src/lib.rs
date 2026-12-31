//! Only catalog entries cross the boundary into Windows.

/// Screen access requires the explicit Vision prefix. Never interpret a
/// substring of a native command or an AI response as a new command.
pub fn question(input: &str) -> Option<(bool, &str)> {
    let line = input.trim();
    let (mode, text) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if mode.eq_ignore_ascii_case("vision") {
        Some((true, text.trim()))
    } else if mode.eq_ignore_ascii_case("ai") {
        Some((false, text.trim()))
    } else {
        None
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Inspect,
    CopyScreen,
    System(&'static str),
    Explorer,
    Uri(&'static str),
}

pub struct Command {
    pub title: &'static str,
    pub target: Target,
    aliases: &'static str,
}

use Target::*;
macro_rules! catalog {
    ($($name:literal, $target:expr, $aliases:literal;)*) => {
        pub static COMMANDS: &[Command] = &[$(Command { title:$name, target:$target, aliases:$aliases }),*];
    }
}

catalog! {
    "Máy tính", System("calc.exe"), "may tinh|calculator|calc";
    "Ghi chú", System("notepad.exe"), "ghi chu|notepad|so tay";
    "Tệp và thư mục", Explorer, "tep va thu muc|tep|thu muc|explorer|file explorer|quan ly tep";
    "Cài đặt", Uri("ms-settings:"), "cai dat|settings";
    "Bluetooth", Uri("ms-settings:bluetooth"), "bluetooth|cai dat bluetooth";
    "Wi-Fi", Uri("ms-settings:network-wifi"), "wi-fi|wifi|cai dat wifi|mang";
    "Âm thanh", Uri("ms-settings:sound"), "am thanh|sound|loa";
    "Màn hình", Uri("ms-settings:display"), "man hinh|display|do phan giai";
    "Trình quản lý tác vụ", System("Taskmgr.exe"), "trinh quan ly tac vu|quan ly tac vu|task manager|taskmgr";
    "Vẽ", System("mspaint.exe"), "ve|paint|mspaint";
    "Chụp màn hình", Uri("ms-screenclip:"), "chup man hinh|screenshot|snip";
    "Windows Update", Uri("ms-settings:windowsupdate"), "windows update|cap nhat windows";
    "Ứng dụng đã cài", Uri("ms-settings:appsfeatures"), "ung dung da cai|ung dung|apps";
    "Pin và nguồn", Uri("ms-settings:powersleep"), "pin va nguon|pin|power";
    "Thông tin máy", Uri("ms-settings:about"), "thong tin may|about";
    "Kiểm tra phần tử", Inspect, "kiem tra phan tu|inspect|soi|uia|overlay";
    "Sao chép màn hình", CopyScreen, "sao chep man hinh|copy screen|capture";
}

pub fn normalize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ' | 'ắ'
            | 'ặ' | 'ẳ' | 'ẵ' => 'a',
            'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' => {
                'e'
            }
            'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' => 'i',
            'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ' | 'ớ'
            | 'ợ' | 'ở' | 'ỡ' => 'o',
            'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' => {
                'u'
            }
            'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
            'đ' => 'd',
            '\u{300}'..='\u{36f}' => continue,
            x if x.is_whitespace() => {
                if out.is_empty() || out.ends_with(' ') {
                    continue;
                }
                ' '
            }
            x => x,
        };
        out.push(c);
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Exact names first. Partial matches are only suggestions in the palette.
pub fn search(input: &str) -> Vec<&'static Command> {
    let query = normalize(input);
    let key = query.strip_prefix("mo ").unwrap_or(&query);
    let mut items = Vec::with_capacity(COMMANDS.len());
    for item in COMMANDS {
        let rank = item
            .aliases
            .split('|')
            .map(|a| {
                if a == key {
                    0
                } else if a.starts_with(key) {
                    1
                } else if a.contains(key) {
                    2
                } else {
                    3
                }
            })
            .min()
            .unwrap_or(3);
        if rank < 3 {
            items.push((rank, item));
        }
    }
    items.sort_by_key(|x| x.0);
    items.into_iter().map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_vision_only() {
        assert_eq!(
            question("  Ai  vision hello "),
            Some((false, "vision hello"))
        );
        assert_eq!(question("VISION Đọc chữ"), Some((true, "Đọc chữ")));
        assert_eq!(question("visionary"), None);
        assert_eq!(question("mở vision"), None);
        assert_eq!(question("vision"), Some((true, "")));
    }
    #[test]
    fn every_title_selects_itself() {
        for item in COMMANDS {
            assert_eq!(search(item.title)[0].target, item.target);
        }
    }
    #[test]
    fn vietnamese() {
        for q in [
            " MỞ  ghi CHÚ ",
            "mo ghi chu",
            "Mơ\u{309} ghi chu\u{301}",
            "Notepad",
        ] {
            assert_eq!(search(q)[0].target, System("notepad.exe"));
        }
    }
    #[test]
    fn reject_unknown_requests() {
        for q in [
            "cmd.exe",
            "mở calc & del",
            "xóa tệp",
            "bật bluetooth",
            "https://example.org",
        ] {
            assert!(search(q).is_empty());
        }
    }
    #[test]
    fn exact_before_partial() {
        assert_eq!(search("màn hình")[0].target, Uri("ms-settings:display"));
        assert_eq!(search("cài đặt").len(), 3);
        assert_eq!(search("").len(), COMMANDS.len());
    }
}

pub mod voice;
