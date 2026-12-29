//! The log file users on Windows can send back: errors and panics, never what was said in a meeting.
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAX_BYTES: u64 = 512 * 1024;

/// Set on Windows only, where a release build has no terminal to print to.
static FILE: OnceLock<PathBuf> = OnceLock::new();
static WRITING: Mutex<()> = Mutex::new(());

/// `report!` prints an error and, on Windows, keeps it in `<data>/logs/app.log`.
macro_rules! report {
    ($($arg:tt)*) => {
        crate::applog::write(format_args!($($arg)*))
    };
}
pub(crate) use report;

pub fn init(data_dir: &Path) {
    if !cfg!(windows) || FILE.set(data_dir.join("logs/app.log")).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        // A formatted message may quote the text it failed on, so only fixed ones are kept.
        let message = panic.payload().downcast_ref::<&str>().copied().unwrap_or("(message left out)");
        let place = panic.location().map(ToString::to_string).unwrap_or_default();
        write(format_args!("panic at {place}: {message}"));
        previous(panic);
    }));
}

pub fn write(message: fmt::Arguments) {
    let message = message.to_string();
    let message = redact(&message);
    // Not `eprintln!`, which panics when there is nowhere to print.
    let _ = writeln!(std::io::stderr(), "{message}");
    if let Some(file) = FILE.get() {
        let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = append(file, MAX_BYTES, &format!("{at} v{} {message}", env!("CARGO_PKG_VERSION")));
    }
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

/// Cuts off what Claude answered, which some of its errors quote.
fn redact(message: &str) -> &str {
    const QUOTES: &str = "không ghi được recap.md";
    message.find(QUOTES).map_or(message, |at| &message[..at + QUOTES.len()])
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
    fn an_answer_quoted_in_an_error_is_not_logged() {
        let error = "Claude chạy xong nhưng không ghi được recap.md. Anh Khoa nói lương là 10 triệu";
        assert_eq!(redact(error), "Claude chạy xong nhưng không ghi được recap.md");
        assert_eq!(redact("Mất mạng"), "Mất mạng");
    }
}
