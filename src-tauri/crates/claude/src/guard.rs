//! The transcript is other people's words and Claude may write in the meeting folder, so what a run is not meant
//! to change is put back afterwards.
use anyhow::{Context, Result};
use recap_lang::{tr, trf};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What Claude Code loads as configuration or instructions from a folder.
const CONFIG: [&str; 5] = [".claude", ".mcp.json", "CLAUDE.md", "CLAUDE.local.md", "AGENTS.md"];

/// The app's own files, which no run may change.
fn is_app_data(path: &Path) -> bool {
    let Some(name) = path.to_str() else { return false };
    matches!(name, "meeting.json" | "transcript.md" | "chat.json" | ".renamed" | "claude.json")
        || (name.starts_with("segments") && name.ends_with(".jsonl") && path.components().count() == 1)
}

fn is_config(path: &Path) -> bool {
    // The disk usually ignores case, so `claude.md` would be loaded too.
    path.iter().any(|part| CONFIG.iter().any(|name| part.eq_ignore_ascii_case(name)))
}

pub struct Guard {
    dir: PathBuf,
    /// Contents of the protected files.
    kept: HashMap<PathBuf, Vec<u8>>,
    /// Copies of all other files (video, screenshots, exports) while the recap is written.
    copies: Option<Copies>,
    /// Everything that was there.
    known: HashSet<PathBuf>,
    /// Whether any new file is unwanted, or only configuration and app data.
    strict: bool,
    /// Files nothing can write, move or delete while this lives. Windows has no instant copy, so this saves
    /// copying the video.
    #[cfg(windows)]
    #[allow(dead_code)] // Held for what closing them ends.
    held: Vec<fs::File>,
}

/// Opens a file so that others may only read it. None when another app is already writing it.
#[cfg(windows)]
fn hold(file: &Path) -> Option<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(file).ok()
}

/// Kept outside the meeting folder. Copying is instant and takes no space on APFS.
struct Copies {
    dir: PathBuf,
    files: HashMap<PathBuf, (u64, SystemTime)>,
}

impl Drop for Copies {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn stamp(file: &Path) -> Option<(u64, SystemTime)> {
    let meta = fs::symlink_metadata(file).ok().filter(|m| m.is_file())?;
    Some((meta.len(), meta.modified().ok()?))
}

impl Guard {
    /// For writing the recap: only recap.md may be added or changed.
    pub fn recap(dir: &Path) -> Result<Guard> {
        Guard::take(dir, true)
    }

    /// For a chat turn: the user may have Claude make files, but not touch the app's data or leave configuration
    /// that later sessions would load.
    pub fn chat(dir: &Path) -> Result<Guard> {
        Guard::take(dir, false)
    }

    fn take(dir: &Path, strict: bool) -> Result<Guard> {
        let mut kept = HashMap::new();
        let mut known = HashSet::new();
        let mut copies = None;
        #[cfg(windows)]
        let mut held = Vec::new();
        if strict {
            let data = dir.parent().and_then(Path::parent).context(tr!("The meeting folder is not valid", "Thư mục cuộc họp không hợp lệ"))?;
            let copy_dir = data.join("guard").join(dir.file_name().context(tr!("The meeting folder is not valid", "Thư mục cuộc họp không hợp lệ"))?);
            // Left over from a run that was killed.
            let _ = fs::remove_dir_all(&copy_dir);
            copies = Some(Copies { dir: copy_dir, files: HashMap::new() });
        }
        walk(dir, Path::new(""), &mut |path, is_file| {
            if is_file && (is_app_data(path) || is_config(path)) {
                kept.insert(path.to_path_buf(), fs::read(dir.join(path)).context(tr!("Could not read the meeting folder", "Không đọc được thư mục cuộc họp"))?);
            } else if let Some(copies) = copies.as_mut().filter(|_| is_file && path != Path::new("recap.md")) {
                #[cfg(windows)]
                if let Some(file) = hold(&dir.join(path)) {
                    held.push(file);
                    known.insert(path.to_path_buf());
                    return Ok(true);
                }
                let copy = copies.dir.join(path);
                fs::create_dir_all(copy.parent().context(tr!("The meeting folder is not valid", "Thư mục cuộc họp không hợp lệ"))?)?;
                let before = stamp(&dir.join(path)).context(tr!("Could not read the meeting folder", "Không đọc được thư mục cuộc họp"))?;
                fs::copy(dir.join(path), copy)
                    .with_context(|| trf!("Could not keep a copy of {}", "Không giữ được bản sao của {}", path.display()))?;
                copies.files.insert(path.to_path_buf(), before);
            }
            known.insert(path.to_path_buf());
            Ok(true)
        })?;
        Ok(Guard {
            dir: dir.to_path_buf(),
            kept,
            copies,
            known,
            strict,
            #[cfg(windows)]
            held,
        })
    }

    /// Puts back all it can, even when some file cannot be moved, and then says so.
    pub fn restore(mut self) -> Result<()> {
        let mut failures = Vec::new();
        let mut unwanted = Vec::new();
        let walked = walk(&self.dir, Path::new(""), &mut |path, is_file| {
            let new = !self.known.contains(path)
                && if self.strict {
                    path != Path::new("recap.md")
                } else {
                    is_config(path) || (is_file && is_app_data(path))
                };
            if new {
                unwanted.push(path.to_path_buf());
            }
            // A new folder goes as a whole.
            Ok(!new)
        });
        failures.extend(walked.err());
        failures.extend(unwanted.iter().filter_map(|path| set_aside(&self.dir, path).err()));
        for (path, before) in self.copies.iter().flat_map(|c| &c.files) {
            failures.extend(self.put_back(path, before).err());
        }
        for (path, old) in &self.kept {
            failures.extend(self.rewrite(path, old).err());
        }
        let Some(failure) = failures.into_iter().next() else { return Ok(()) };
        if let Some(copies) = self.copies.take() {
            keep(copies);
        }
        Err(failure.context(tr!(
            "Could not restore the whole meeting folder. A file may be open in another app",
            "Chưa khôi phục được hết thư mục cuộc họp, có thể một file đang mở trong ứng dụng khác"
        )))
    }

    fn put_back(&self, path: &Path, before: &(u64, SystemTime)) -> Result<()> {
        let file = self.dir.join(path);
        if stamp(&file).as_ref() == Some(before) {
            return Ok(());
        }
        if fs::symlink_metadata(&file).is_ok() {
            set_aside(&self.dir, path)?;
        }
        if let (Some(parent), Some(copies)) = (file.parent(), &self.copies) {
            fs::create_dir_all(parent)?;
            fs::copy(copies.dir.join(path), &file)
                .with_context(|| trf!("Could not restore {}", "Không khôi phục được {}", path.display()))?;
        }
        Ok(())
    }

    fn rewrite(&self, path: &Path, old: &[u8]) -> Result<()> {
        let file = self.dir.join(path);
        let plain = fs::symlink_metadata(&file).is_ok_and(|m| m.is_file());
        if plain && fs::read(&file).is_ok_and(|now| now == old) {
            return Ok(());
        }
        // Never write through a link put in its place.
        if !plain && fs::symlink_metadata(&file).is_ok() {
            set_aside(&self.dir, path)?;
        }
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&file, old).with_context(|| trf!("Could not restore {}", "Không khôi phục được {}", path.display()))
    }
}

/// Moves the copies where no later run removes them.
fn keep(copies: Copies) {
    let mut name = copies.dir.file_name().unwrap_or_default().to_os_string();
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    name.push(format!("-kept-{}", now.as_secs()));
    if fs::rename(&copies.dir, copies.dir.with_file_name(name)).is_err() {
        std::mem::forget(copies);
    }
}

/// Visits every entry below `dir` without following links; `visit` says whether to go into a folder.
fn walk(dir: &Path, below: &Path, visit: &mut dyn FnMut(&Path, bool) -> Result<bool>) -> Result<()> {
    for entry in fs::read_dir(dir.join(below))? {
        let entry = entry?;
        let path = below.join(entry.file_name());
        let kind = entry.file_type()?;
        if visit(&path, kind.is_file())? && kind.is_dir() {
            walk(dir, &path, visit)?;
        }
    }
    Ok(())
}

/// Moves `dir/path` to `<data>/quarantine/<meeting>/path`: out of the way of later runs, but not lost.
pub fn set_aside(dir: &Path, path: &Path) -> Result<()> {
    let data = dir.parent().and_then(Path::parent).context(tr!("The meeting folder is not valid", "Thư mục cuộc họp không hợp lệ"))?;
    let target = data.join("quarantine").join(dir.file_name().context(tr!("The meeting folder is not valid", "Thư mục cuộc họp không hợp lệ"))?).join(path);
    let mut free = target.clone();
    let mut n = 1;
    while fs::symlink_metadata(&free).is_ok() {
        n += 1;
        free = target.with_file_name(format!("{n}-{}", target.file_name().unwrap_or_default().to_string_lossy()));
    }
    if let Some(parent) = free.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(dir.join(path), free).with_context(|| {
        trf!("Could not move {} out of the meeting folder", "Không chuyển được {} ra khỏi thư mục cuộc họp", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_the_recap_leaves_every_other_file_as_it_was() {
        let data = std::env::temp_dir().join(format!("recap-guard-{}", std::process::id()));
        let dir = data.join("meetings/2026-01-01_10-00-00");
        fs::create_dir_all(dir.join("shots")).unwrap();
        for name in ["video.mp4", "viec.csv", "shots/00-00-01.jpg", "recap.md"] {
            fs::write(dir.join(name), "old").unwrap();
        }
        let guard = Guard::recap(&dir).unwrap();
        // Refused outright on Windows, put back elsewhere.
        let _ = fs::write(dir.join("viec.csv"), "tampered");
        fs::write(dir.join("recap.md"), "new").unwrap();
        let _ = fs::remove_dir_all(dir.join("shots"));
        guard.restore().unwrap();
        for name in ["video.mp4", "viec.csv", "shots/00-00-01.jpg"] {
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), "old", "{name}");
        }
        assert_eq!(fs::read_to_string(dir.join("recap.md")).unwrap(), "new");
        assert!(!data.join("guard/2026-01-01_10-00-00").exists());
        fs::remove_dir_all(data).unwrap();
    }

    /// On Windows a file open in another app cannot be moved; that must not leave the rest tampered with.
    #[test]
    fn a_file_that_cannot_be_moved_does_not_stop_the_rest_from_being_restored() {
        let data = std::env::temp_dir().join(format!("recap-guard-stuck-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        let dir = data.join("meetings/2026-01-01_10-00-00");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("transcript.md"), "old").unwrap();
        fs::write(dir.join("notes.csv"), "old").unwrap();
        // Nothing can be set aside: the quarantine folder cannot be made.
        fs::write(data.join("quarantine"), "").unwrap();
        let guard = Guard::recap(&dir).unwrap();
        fs::write(dir.join("extra.csv"), "new").unwrap();
        fs::remove_file(dir.join("notes.csv")).and_then(|()| fs::create_dir(dir.join("notes.csv"))).unwrap();
        fs::write(dir.join("transcript.md"), "tampered").unwrap();
        assert!(guard.restore().is_err());
        assert_eq!(fs::read_to_string(dir.join("transcript.md")).unwrap(), "old");
        // The only good copy of what could not be put back is kept.
        let kept: Vec<_> = fs::read_dir(data.join("guard")).unwrap().flatten().map(|e| e.path().join("notes.csv")).collect();
        assert!(kept.iter().any(|f| fs::read_to_string(f).is_ok_and(|t| t == "old")), "{kept:?}");
        fs::remove_dir_all(data).unwrap();
    }
}
