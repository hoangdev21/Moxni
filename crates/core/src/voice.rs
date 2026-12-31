//! Speech can only auto-open exact, allowlisted local destinations.
//! A screen capture always needs Enter and Agent retains its approval step.
use super::{COMMANDS, Target, normalize};

#[derive(Debug, PartialEq)]
pub enum Intent {
    Open(&'static str),
    Ask(String),
    Plan(String),
    Review(String),
}

pub fn route(transcript: &str) -> Intent {
    let clean = transcript.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = clean.trim_end_matches(['.', ',', '!', '?', '。']).trim();
    let words: Vec<_> = text.split_whitespace().collect();
    let rest = |n: usize| words.get(n..).unwrap_or_default().join(" ");
    let normalized = normalize(text);
    if let Some(key) = normalized.strip_prefix("mo ") {
        let key = match key {
            "ung dung may tinh" => "may tinh",
            "ung dung ghi chu" => "ghi chu",
            "cai dat am thanh" => "am thanh",
            "cai dat man hinh" => "man hinh",
            "cai dat wi-fi" => "cai dat wifi",
            _ => key,
        };
        if let Some(cmd) = COMMANDS
            .iter()
            .find(|c| c.aliases.split('|').any(|s| s == key))
            && (matches!(cmd.target, Target::System(_) | Target::Explorer)
                || matches!(cmd.target,Target::Uri(uri) if uri.starts_with("ms-settings:")))
        {
            return Intent::Open(cmd.title);
        }
    }
    let prefix = words
        .first()
        .map(|s| s.trim_end_matches([',', ':']).to_lowercase())
        .unwrap_or_default();
    if words.len() > 1 {
        if prefix == "hỏi" || prefix == "ai" {
            return Intent::Ask(rest(1));
        }
        if normalized.starts_with("xem man hinh")
            && words.len() > 3
            && normalize(words[2].trim_end_matches([',', ':'])) == "hinh"
        {
            return Intent::Review(format!("vision {}", rest(3)));
        }
        if matches!(prefix.as_str(), "nhập" | "gõ" | "bật" | "tắt" | "chọn") && !text.contains('"')
        {
            let verb = if prefix == "gõ" { "nhập" } else { &prefix };
            return Intent::Plan(format!("agent {verb} \"{}\"", rest(1)));
        }
    }
    Intent::Review(clean)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_only() {
        assert_eq!(route(" MỞ  máy tính. "), Intent::Open("Máy tính"));
        assert_eq!(route("Mở cài đặt âm thanh."), Intent::Open("Âm thanh"));
        for s in [
            "Mở máy",
            "Mở ký chủ.",
            "Mở máy tính rồi xóa",
            "mở chụp màn hình",
            "mở sao chép màn hình",
            "chụp màn hình",
            "hủy",
            "",
        ] {
            assert!(matches!(route(s), Intent::Review(_)), "{s}");
        }
    }
    #[test]
    fn modes() {
        assert_eq!(
            route("Hỏi, thủ đô Việt Nam là gì?"),
            Intent::Ask("thủ đô Việt Nam là gì".into())
        );
        assert_eq!(
            route("Xem màn hình, có gì?"),
            Intent::Review("vision có gì".into())
        );
        assert_eq!(
            route("Nhập Xin chào Việt Nam."),
            Intent::Plan("agent nhập \"Xin chào Việt Nam\"".into())
        );
        assert_eq!(
            route("Bật ghi nhớ."),
            Intent::Plan("agent bật \"ghi nhớ\"".into())
        );
        assert!(matches!(
            route("Nhập \"a\" rồi bật \"b\""),
            Intent::Review(_)
        ));
    }
}
