//! Only resolve shortcuts indexed from Windows Start Menu directories.
use super::*;
use moxni_core::normalize;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};
static APPS: OnceLock<Vec<(String, PathBuf)>> = OnceLock::new();
fn collect(dir: &Path, depth: u8, out: &mut Vec<(String, PathBuf)>) {
    use std::os::windows::fs::MetadataExt;
    if depth == 0 {
        return;
    }
    let Ok(entries) = dir.read_dir() else { return };
    for e in entries.flatten() {
        if out.len() >= 4096 {
            break;
        }
        let Ok(meta) = e.metadata() else { continue };
        if meta.file_attributes() & 0x400 != 0 {
            continue;
        }
        let path = e.path();
        if meta.is_dir() {
            collect(&path, depth - 1, out);
            continue;
        }
        if path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("lnk"))
            && let Some(stem) = path.file_stem().and_then(|v| v.to_str())
        {
            out.push((normalize(stem), path))
        }
    }
}
fn index() -> Vec<(String, PathBuf)> {
    let mut list = vec![];
    for key in ["APPDATA", "ProgramData"] {
        if let Some(base) = std::env::var_os(key) {
            collect(
                &PathBuf::from(base).join("Microsoft/Windows/Start Menu/Programs"),
                7,
                &mut list,
            );
        }
    }
    list.sort();
    list
}
pub fn opening(line: &str) -> bool {
    let key = normalize(line);
    key.starts_with("mo ") || key.starts_with("open ")
}
fn resolve<'a>(line: &str, apps: &'a [(String, PathBuf)]) -> Result<&'a Path, String> {
    let query = normalize(line);
    let key = ["mo ung dung ", "mo app ", "mo ", "open "]
        .iter()
        .find_map(|p| query.strip_prefix(p))
        .unwrap_or_default()
        .trim_matches('"');
    if key.is_empty() {
        return Err("Nhập tên ứng dụng trong Start Menu.".into());
    }
    let mut matches: Vec<_> = apps.iter().filter(|(name, _)| name == key).collect();
    if matches.is_empty() && key.chars().count() >= 3 {
        matches.extend(apps.iter().filter(|(name, _)| {
            name.ends_with(&format!(" {key}"))
                && !["uninstall", "remove", "go cai dat", "setup", "install"]
                    .iter()
                    .any(|term| name.contains(term))
        }));
    }
    match &matches[..] {
        [(_, path)] => Ok(path),
        [] => Err("Chưa tìm thấy ứng dụng này. Hãy thử lại với tên trong Start Menu.".into()),
        _ => Err(format!(
            "Có nhiều kết quả. Hãy nhập tên đầy đủ.\n{}",
            matches
                .iter()
                .take(6)
                .map(|e| e.0.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        )),
    }
}
pub fn launch(hwnd: HWND, line: &str) {
    use std::os::windows::ffi::OsStrExt;
    let path = match resolve(line, APPS.get_or_init(index)) {
        Ok(path) => path,
        Err(e) => return ai::display(hwnd, &e),
    };
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        if ShellExecuteW(
            hwnd,
            w!("open"),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as usize
            <= 32
        {
            ai::display(hwnd, "Không mở được lối tắt này.");
        } else if !live::active() {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}
#[test]
fn shortcuts_only() {
    let apps = vec![
        ("google chrome".into(), "chrome.lnk".into()),
        ("studio code".into(), "editor.lnk".into()),
        ("other code".into(), "other.lnk".into()),
    ];
    assert_eq!(
        resolve("Mở Chrome", &apps).unwrap(),
        Path::new("chrome.lnk")
    );
    for s in [
        "mở code",
        "mở chrome --flag",
        "mở ../a.exe",
        "mở https://test",
    ] {
        assert!(resolve(s, &apps).is_err())
    }
}

#[test]
#[ignore = "requires Start Menu shortcuts, never executes them"]
fn installed_shortcuts() {
    let entries = index();
    let unique = entries
        .iter()
        .filter(|(name, path)| resolve(&format!("mở {name}"), &entries) == Ok(path.as_path()))
        .count();
    println!("Unique {unique} out of {}", entries.len());
    assert!(unique > 0);
}
