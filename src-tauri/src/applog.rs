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
    // Words of the app's own messages in both languages; the first that is in the message names it.
    const KINDS: [(&str, &str, &str); 20] = [
        ("did not write recap.md", "không ghi được recap.md", "no recap written"),
        ("not signed in", "chưa đăng nhập", "signed out"),
        ("usage limit", "hết hạn mức", "usage limit"),
        ("Could not connect", "Không kết nối", "network"),
        ("overloaded", "quá tải", "overloaded"),
        ("Claude reported an error", "Claude báo lỗi", "claude error"),
        ("Claude Code was not found", "Không tìm thấy Claude Code", "cli missing"),
        ("Could not run Claude Code", "Không chạy được Claude Code", "cli did not start"),
        ("Could not start recording", "Không bắt đầu ghi", "capture start"),
        ("Could not download the language", "Không tải được ngôn ngữ", "download"),
        ("Could not save the language", "Không lưu được ngôn ngữ", "write"),
        ("speech model", "mô hình", "speech model"),
        ("Could not restore", "khôi phục", "restore"),
        ("Could not open", "Không mở được", "open"),
        ("Could not write", "Không ghi được", "write"),
        // What the Windows encoder was doing when it failed.
        ("Could not write the video", "ghi hình", "write"),
        ("Could not write the audio", "ghi tiếng", "write"),
        ("Could not record", "Không ghi được", "write"),
        ("cannot be recorded", "Không ghi được", "write"),
        ("Could not read", "Không đọc được", "read"),
    ];
    // What follows these words is Claude's or the CLI's own text, and so are any numbers in it.
    const QUOTING: [&str; 6] = ["no recap written", "signed out", "usage limit", "network", "overloaded", "claude error"];
    let kind = KINDS.iter().find(|(en, vi, _)| message.contains(en) || message.contains(vi)).map_or("other", |(.., kind)| kind);
    let mut out = kind.to_string();
    if QUOTING.contains(&kind) {
        return out;
    }
    let number = |text: &str| text.chars().take_while(char::is_ascii_digit).collect::<String>();
    // HRESULTs.
    for (at, _) in message.match_indices("0x") {
        let digits: String = message[at + 2..].chars().take_while(char::is_ascii_hexdigit).collect();
        if digits.len() == 8 {
            out += &format!(" 0x{digits}");
        }
    }
    for (before, label) in [("os error ", "os error"), ("(code ", "code"), ("(mã ", "code"), ("(curl ", "curl")] {
        // Only `os::open` writes a bare code.
        if label == "code" && kind != "open" {
            continue;
        }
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
    fn an_error_in_english_is_logged_the_same_way() {
        let quoted = "Claude finished but did not write recap.md. Sean said the salary is 10,000";
        assert_eq!(cause(quoted), "no recap written");
        assert_eq!(cause("Claude is not signed in. (secret)"), "signed out");
        assert_eq!(cause("Claude reported an error. (secret of the meeting)"), "claude error");
        assert_eq!(cause("Could not start recording: Encoder error (0x80004005)"), "capture start 0x80004005");
        assert_eq!(cause("Could not start transcribing: Could not load the speech model in /x: bad"), "speech model");
        assert_eq!(cause(r"Could not write C:\Users\Tai\x.json: Access is denied. (os error 5)"), "write (os error 5)");
        assert_eq!(cause("Could not open it (code 31)."), "open (code 31)");
        for message in ["Could not download the language. Check it. (curl 6)", "Không tải được ngôn ngữ. Hãy kiểm tra. (curl 6)"] {
            assert_eq!(cause(message), "download (curl 6)");
        }
        assert_eq!(cause("Sean's salary"), "other");
        for (en, vi) in [
            ("Could not record the screen (Direct3D)", "Không ghi được màn hình (Direct3D)"),
            ("The selected screen cannot be recorded.", "Không ghi được màn hình đã chọn."),
            ("Could not write the video: x", "ghi hình: x"),
            ("Could not write the audio: x", "ghi tiếng: x"),
        ] {
            assert_eq!((cause(en).as_str(), cause(vi).as_str()), ("write", "write"), "{en}");
        }
    }

    #[test]
    fn numbers_in_claudes_words_are_not_logged() {
        for message in [
            "Claude finished but did not write recap.md. The door (code 4711) and 0x12345678",
            "Claude reported an error. (code 4711)",
            "Claude báo lỗi. ((mã 4711) os error 4711)",
            "Claude is not signed in. Open Claude Code and sign in again. (401 (code 4711))",
            "Could not connect to Claude. (os error 4711)",
            "The door (code 4711)",
        ] {
            let logged = cause(message);
            assert!(!logged.contains(|c: char| c.is_ascii_digit()), "{logged}");
        }
        assert_eq!(cause("Could not run Claude Code (No such file (os error 2))."), "cli did not start (os error 2)");
    }

    #[test]
    fn the_user_folder_is_shortened() {
        assert_eq!(hide_home(r"panic at C:\Users\Tài\app\x.rs", r"C:\Users\Tài"), r"panic at ~\app\x.rs");
        assert_eq!(hide_home("nothing", ""), "nothing");
    }
}
