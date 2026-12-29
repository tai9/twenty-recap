//! The log file users on Windows can send back: errors and panics, never what was said in a meeting.
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAX_BYTES: u64 = 512 * 1024;

/// Set on Windows only, where a release build has no terminal to print to.
static FILE: OnceLock<PathBuf> = OnceLock::new();
static WRITING: Mutex<()> = Mutex::new(());

pub fn init(data_dir: &Path) {
    if !cfg!(windows) || FILE.set(data_dir.join("logs/app.log")).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        // A formatted message may quote the text it failed on, so only fixed ones are kept.
        let message = panic.payload().downcast_ref::<&str>().copied().unwrap_or("(message left out)");
        let place = panic.location().map(ToString::to_string).unwrap_or_default();
        note(&format!("panic at {place}: {message}"));
        previous(panic);
    }));
}

/// Prints an error in full. The file only gets its kind and codes: the words may be Claude's or the meeting's.
pub fn report(what: &'static str, error: impl fmt::Display) {
    let message = format!("{error:#}");
    // Not `eprintln!`, which panics when there is nowhere to print.
    let _ = writeln!(std::io::stderr(), "{what}: {message}");
    keep(&format!("{what}: {}", cause(&message)));
}

/// For a line made only of fixed words and numbers.
pub fn note(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
    keep(line);
}

fn keep(line: &str) {
    let Some(file) = FILE.get() else { return };
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let _ = append(file, MAX_BYTES, &format!("{at} v{} {}", env!("CARGO_PKG_VERSION"), hide_home(line, &home)));
}

/// Appends a line; a file that has grown past `max` bytes becomes `<name>.1` first.
fn append(path: &Path, max: u64, line: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() >= max) {
        let mut old = path.as_os_str().to_os_string();
        old.push(".1");
        std::fs::rename(path, old)?;
    }
    writeln!(std::fs::OpenOptions::new().create(true).append(true).open(path)?, "{line}")
}

/// What the file says about an error: a fixed kind and its codes, none of its words.
fn cause(message: &str) -> String {
    // Words of the app's own messages; the first that is in the message names it.
    const KINDS: [(&str, &str); 14] = [
        ("không ghi được recap.md", "no recap written"),
        ("chưa đăng nhập", "signed out"),
        ("hết hạn mức", "usage limit"),
        ("Không kết nối", "network"),
        ("quá tải", "overloaded"),
        ("Claude báo lỗi", "claude error"),
        ("Không tìm thấy Claude Code", "cli missing"),
        ("Không chạy được Claude Code", "cli did not start"),
        ("Không bắt đầu ghi", "capture start"),
        ("mô hình", "speech model"),
        ("khôi phục", "restore"),
        ("Không mở được", "open"),
        ("Không ghi được", "write"),
        ("Không đọc được", "read"),
    ];
    let mut out = KINDS.iter().find(|(words, _)| message.contains(words)).map_or("other", |(_, kind)| kind).to_string();
    let number = |text: &str| text.chars().take_while(char::is_ascii_digit).collect::<String>();
    // HRESULTs.
    for (at, _) in message.match_indices("0x") {
        let digits: String = message[at + 2..].chars().take_while(char::is_ascii_hexdigit).collect();
        if digits.len() == 8 {
            out += &format!(" 0x{digits}");
        }
    }
    for (before, label) in [("os error ", "os error"), ("(mã ", "code")] {
        for (at, _) in message.match_indices(before) {
            let code = number(&message[at + before.len()..]);
            if !code.is_empty() {
                out += &format!(" ({label} {code})");
            }
        }
    }
    out
}

fn hide_home(line: &str, home: &str) -> String {
    if home.is_empty() { line.to_string() } else { line.replace(home, "~") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_keeps_one_old_file_and_stays_small() {
        let root = std::env::temp_dir().join(format!("recap-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join("logs/app.log");
        for i in 0..100 {
            append(&path, 200, &format!("line {i:03}")).unwrap();
        }
        let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
        assert!((1..=220).contains(&size(&path)));
        assert!((1..=220).contains(&size(&root.join("logs/app.log.1"))));
        assert!(std::fs::read_to_string(&path).unwrap().ends_with("line 099\n"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_the_kind_and_the_codes_of_an_error_are_logged() {
        let quoted = "Claude chạy xong nhưng không ghi được recap.md. Anh Khoa nói lương là 10 triệu";
        assert_eq!(cause(quoted), "no recap written");
        assert_eq!(cause("Claude báo lỗi. (bí mật của cuộc họp)"), "claude error");
        assert_eq!(cause("Không bắt đầu ghi được: Lỗi mã hoá (0x80004005)"), "capture start 0x80004005");
        assert_eq!(cause(r"Không ghi được C:\Users\Tai\x.json: Access is denied. (os error 5)"), "write (os error 5)");
        assert_eq!(cause("Không mở được (mã 31)."), "open (code 31)");
        assert_eq!(cause("lương của anh Khoa"), "other");
    }

    #[test]
    fn the_user_folder_is_shortened() {
        assert_eq!(hide_home(r"panic at C:\Users\Tài\app\x.rs", r"C:\Users\Tài"), r"panic at ~\app\x.rs");
        assert_eq!(hide_home("nothing", ""), "nothing");
    }
}
