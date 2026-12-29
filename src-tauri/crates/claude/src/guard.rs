//! The transcript is other people's words and Claude may write in the meeting folder, so what a run is not meant
//! to change is put back afterwards.
use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// What Claude Code loads as configuration or instructions from a folder.
const CONFIG: [&str; 5] = [".claude", ".mcp.json", "CLAUDE.md", "CLAUDE.local.md", "AGENTS.md"];

/// The app's own files, which no run may change.
fn is_app_data(path: &Path) -> bool {
    let Some(name) = path.to_str() else { return false };
    matches!(name, "meeting.json" | "transcript.md" | "chat.json" | ".renamed" | "claude.json")
        || (name.starts_with("segments") && name.ends_with(".jsonl") && !name.contains('/'))
}

fn is_config(path: &Path) -> bool {
    // The disk usually ignores case, so `claude.md` would be loaded too.
    path.iter().any(|part| CONFIG.iter().any(|name| part.eq_ignore_ascii_case(name)))
}

pub struct Guard {
    dir: PathBuf,
    /// Contents of the protected files.
    kept: HashMap<PathBuf, Vec<u8>>,
    /// Everything that was there.
    known: HashSet<PathBuf>,
    /// Whether any new file is unwanted, or only configuration and app data.
    strict: bool,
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
        walk(dir, Path::new(""), &mut |path, is_file| {
            if is_file && (is_app_data(path) || is_config(path)) {
                kept.insert(path.to_path_buf(), fs::read(dir.join(path)).context("Không đọc được thư mục cuộc họp")?);
            }
            known.insert(path.to_path_buf());
            Ok(true)
        })?;
        Ok(Guard { dir: dir.to_path_buf(), kept, known, strict })
    }

    pub fn restore(self) -> Result<()> {
        let mut unwanted = Vec::new();
        walk(&self.dir, Path::new(""), &mut |path, is_file| {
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
        })?;
        for path in unwanted {
            set_aside(&self.dir, &path)?;
        }
        for (path, old) in &self.kept {
            let file = self.dir.join(path);
            let plain = fs::symlink_metadata(&file).is_ok_and(|m| m.is_file());
            if plain && fs::read(&file).is_ok_and(|now| now == *old) {
                continue;
            }
            // Never write through a link put in its place.
            if !plain && fs::symlink_metadata(&file).is_ok() {
                set_aside(&self.dir, path)?;
            }
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&file, old).context("Không khôi phục được dữ liệu cuộc họp")?;
        }
        Ok(())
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
fn set_aside(dir: &Path, path: &Path) -> Result<()> {
    let data = dir.parent().and_then(Path::parent).context("Thư mục cuộc họp không hợp lệ")?;
    let target = data.join("quarantine").join(dir.file_name().context("Thư mục cuộc họp không hợp lệ")?).join(path);
    let mut free = target.clone();
    let mut n = 1;
    while fs::symlink_metadata(&free).is_ok() {
        n += 1;
        free = target.with_file_name(format!("{n}-{}", target.file_name().unwrap_or_default().to_string_lossy()));
    }
    if let Some(parent) = free.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(dir.join(path), free).context("Không dọn được file lạ trong thư mục cuộc họp")
}
