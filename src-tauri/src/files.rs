//! Files of a meeting folder as the chat sees them: what a turn made, what may be opened, what is attached.
use anyhow::{Context, Result, bail};
use recap_core::model::ChatFile;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub type Snapshot = HashMap<PathBuf, (SystemTime, u64)>;

/// The app's own files and folders at the top of a meeting folder.
fn is_apps(name: &str) -> bool {
    matches!(name, "meeting.json" | "transcript.md" | "recap.md" | "chat.json" | "claude.json" | "video.mp4" | "shots" | "attachments")
        || (name.starts_with("segments") && name.ends_with(".jsonl"))
        || name.contains(".tmp-")
}

/// The files in the meeting folder that are not the app's own.
pub fn snapshot(dir: &Path) -> Snapshot {
    let mut found = Snapshot::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(below) = folders.pop() {
        for entry in fs::read_dir(dir.join(&below)).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || (below.as_os_str().is_empty() && is_apps(&name)) {
                continue;
            }
            // Links are not followed: neither call resolves them.
            let (Ok(kind), Ok(meta)) = (entry.file_type(), entry.metadata()) else { continue };
            let path = below.join(entry.file_name());
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() {
                found.insert(path, (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len()));
            }
        }
    }
    found
}

/// Files made or changed since `before`, by name.
pub fn changed(before: &Snapshot, dir: &Path) -> Vec<ChatFile> {
    let mut files: Vec<ChatFile> = snapshot(dir)
        .into_iter()
        .filter(|(path, now)| before.get(path) != Some(now))
        .map(|(path, (_, bytes))| ChatFile {
            name: path.to_string_lossy().into_owned(),
            path: dir.join(&path).to_string_lossy().into_owned(),
            bytes,
        })
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    // A command such as an install may write thousands.
    files.truncate(50);
    files
}

#[derive(Debug, PartialEq)]
pub enum Open {
    /// Hand it to its default app.
    Launch(PathBuf),
    /// Anything that might run is only shown in Finder.
    Reveal(PathBuf),
}

/// Documents and media that their default app only displays.
const LAUNCHABLE: [&str; 22] = [
    "csv", "tsv", "xlsx", "xls", "numbers", "docx", "doc", "pages", "pptx", "ppt", "key", "pdf", "txt", "md", "json",
    "png", "jpg", "jpeg", "gif", "webp", "mp4", "ics",
];

/// Refuses whatever is not a file inside the meeting folder once links and `..` are resolved.
pub fn openable(dir: &Path, path: &Path) -> Result<Open> {
    let dir = dir.canonicalize().context("Không tìm thấy thư mục cuộc họp")?;
    let file = path.canonicalize().context("Không tìm thấy tệp")?;
    if !file.starts_with(&dir) || !file.is_file() {
        bail!("Chỉ mở được tệp trong thư mục của buổi họp này.");
    }
    let known = file.extension().and_then(|e| e.to_str()).is_some_and(|e| LAUNCHABLE.contains(&e.to_lowercase().as_str()));
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(&file)?.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let executable = false;
    Ok(if known && !executable { Open::Launch(file) } else { Open::Reveal(file) })
}

/// A path in `<dir>/attachments` under a safe version of `name` that is not taken.
fn free_name(dir: &Path, name: &str) -> Result<PathBuf> {
    let folder = dir.join("attachments");
    fs::create_dir_all(&folder).context("Không tạo được thư mục đính kèm")?;
    let name: String = name.rsplit(['/', '\\']).find(|p| !p.trim().is_empty()).unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
    let name = name.trim().trim_start_matches('.');
    let name = if name.is_empty() { "tep" } else { name };
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) => (stem, format!(".{extension}")),
        None => (name, String::new()),
    };
    let mut path = folder.join(name);
    let mut n = 1;
    while fs::symlink_metadata(&path).is_ok() {
        n += 1;
        path = folder.join(format!("{stem}-{n}{extension}"));
    }
    Ok(path)
}

/// Puts `data` in `<dir>/attachments` under a safe version of `name` that is not taken.
pub fn attach(dir: &Path, name: &str, data: &[u8]) -> Result<PathBuf> {
    let path = free_name(dir, name)?;
    fs::write(&path, data).context("Không lưu được tệp đính kèm")?;
    Ok(path)
}

/// The path to mention for an attachment: what is elsewhere is copied into the meeting folder first.
pub fn stage(dir: &Path, source: &Path) -> Result<PathBuf> {
    let real = source.canonicalize().with_context(|| format!("Không tìm thấy tệp {}", source.display()))?;
    if !real.is_file() {
        bail!("Chỉ đính kèm được tệp, không đính kèm được thư mục.");
    }
    let name = real.file_name().context("Tệp đính kèm không có tên")?;
    let folder = dir.join("attachments");
    if folder.canonicalize().is_ok_and(|f| real.parent() == Some(f.as_path())) {
        return Ok(folder.join(name));
    }
    let path = free_name(dir, &name.to_string_lossy())?;
    fs::copy(&real, &path).context("Không chép được tệp đính kèm")?;
    Ok(path)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// (root, meeting folder)
    fn meeting(name: &str) -> (Tmp, PathBuf) {
        let root = std::env::temp_dir().join(format!("recap-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("meeting/shots")).unwrap();
        (Tmp(root.clone()), root.join("meeting"))
    }

    #[test]
    fn reports_what_a_turn_made_or_changed_but_not_app_files() {
        let (_t, dir) = meeting("changed");
        fs::write(dir.join("old.csv"), "a").unwrap();
        fs::write(dir.join("same.txt"), "a").unwrap();
        let before = snapshot(&dir);
        fs::write(dir.join("old.csv"), "abc").unwrap();
        fs::create_dir_all(dir.join("out")).unwrap();
        fs::write(dir.join("out/việc cần làm.xlsx"), "xx").unwrap();
        fs::create_dir_all(dir.join("attachments")).unwrap();
        for app in ["meeting.json", "segments.jsonl", "transcript.md", "recap.md", "chat.json", "claude.json", "video.mp4",
            "meeting.tmp-1-2", "shots/00-00-01.jpg", "attachments/in.png", ".renamed"]
        {
            fs::write(dir.join(app), "x").unwrap();
        }
        let files = changed(&before, &dir);
        let found: Vec<(&str, u64)> = files.iter().map(|f| (f.name.as_str(), f.bytes)).collect();
        assert_eq!(found, [("old.csv", 3), ("out/việc cần làm.xlsx", 2)]);
        assert_eq!(Path::new(&files[0].path), dir.join("old.csv"));
    }

    #[test]
    fn opens_only_documents_inside_the_meeting_folder() {
        let (t, dir) = meeting("open");
        fs::write(t.0.join("secret.txt"), "x").unwrap();
        fs::write(dir.join("a.xlsx"), "x").unwrap();
        symlink(t.0.join("secret.txt"), dir.join("link.txt")).unwrap();
        assert!(matches!(openable(&dir, &dir.join("a.xlsx")).unwrap(), Open::Launch(_)));
        for outside in [t.0.join("secret.txt"), dir.join("../secret.txt"), dir.join("link.txt"), dir.join("shots"), dir.join("no")] {
            assert!(openable(&dir, &outside).is_err(), "{outside:?}");
        }
        for name in ["run.command", "x.sh", "x.html", "noext", "x.webloc"] {
            fs::write(dir.join(name), "x").unwrap();
            assert!(matches!(openable(&dir, &dir.join(name)).unwrap(), Open::Reveal(_)), "{name}");
        }
        fs::set_permissions(dir.join("a.xlsx"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(openable(&dir, &dir.join("a.xlsx")).unwrap(), Open::Reveal(_)));
        fs::create_dir_all(dir.join("Evil.app")).unwrap();
        assert!(openable(&dir, &dir.join("Evil.app")).is_err());
    }

    #[test]
    fn attachments_get_safe_unused_names_inside_the_folder() {
        let (t, dir) = meeting("attach");
        let first = attach(&dir, "../../ảnh chụp.png", b"1").unwrap();
        assert_eq!(first, dir.join("attachments/ảnh chụp.png"));
        assert_eq!(attach(&dir, "ảnh chụp.png", b"2").unwrap(), dir.join("attachments/ảnh chụp-2.png"));
        for bad in ["..", "", ".hidden", "a/\n"] {
            let path = attach(&dir, bad, b"x").unwrap();
            assert_eq!(path.parent().unwrap(), dir.join("attachments"), "{bad:?}");
            assert!(!path.file_name().unwrap().to_str().unwrap().starts_with('.'));
        }
        // Already in place: not copied again. From elsewhere: copied.
        assert_eq!(stage(&dir, &first).unwrap(), first);
        fs::write(t.0.join("kế hoạch.pdf"), "p").unwrap();
        let staged = stage(&dir, &t.0.join("kế hoạch.pdf")).unwrap();
        assert_eq!(staged, dir.join("attachments/kế hoạch.pdf"));
        assert_eq!(fs::read_to_string(staged).unwrap(), "p");
        assert!(stage(&dir, &t.0.join("missing")).is_err());
    }
}
