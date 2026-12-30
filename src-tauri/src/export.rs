//! Saving a copy of a meeting to a folder the user picks. The meeting itself stays where the chat can work on it.
use crate::applog::report;
use crate::files;
use crate::jobs::Counted;
use crate::logic::is_processing;
use crate::state::{self, emit, lock};
use anyhow::{Context, Result, bail};
use chrono::DateTime;
use recap_core::model::{Meeting, MeetingStatus};
use serde::Serialize;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

/// The last copy made of a meeting while the app runs.
#[derive(Clone, Debug, Serialize)]
pub struct Saved {
    pub path: PathBuf,
    /// The transcript or the recap is still being written; it is added when done.
    pub pending: bool,
    pub error: Option<String>,
}

/// Asks where to, then copies. False when the user cancelled.
pub fn save(app: &AppHandle, id: &str) -> Result<bool> {
    let state = state::get(app);
    if state.store.get(id)?.status == MeetingStatus::Recording {
        bail!("Buổi này đang được ghi.");
    }
    let Some(picked) = app.dialog().file().blocking_pick_folder() else { return Ok(false) };
    let parent = picked.into_path().context("Không đọc được đường dẫn đã chọn")?;
    let inside = |root: &Path| dunce::canonicalize(root).ok().zip(dunce::canonicalize(&parent).ok()).is_some_and(|(r, p)| p.starts_with(r));
    if inside(&state.data_dir) {
        bail!("Đây là thư mục riêng của app. Hãy chọn thư mục khác.");
    }
    let _counted = Counted::new(app);
    // Held while copying: a recap that ends meanwhile then finds this copy and completes it.
    let mut saves = lock(&state.saves);
    let meeting = state.store.get(id)?;
    let pending = is_processing(meeting.status);
    let path = new_folder(&parent, &folder_name(&meeting))?;
    if let Err(e) = copy(&state.store.dir(id)?, &path, !pending) {
        let _ = fs::remove_dir_all(&path);
        return Err(e);
    }
    saves.insert(id.to_string(), Saved { path, pending, error: None });
    drop(saves);
    emit(app, "meeting:updated", &meeting);
    Ok(true)
}

/// Adds what was still being written when the user saved.
pub fn complete(app: &AppHandle, id: &str) {
    let state = state::get(app);
    let mut saves = lock(&state.saves);
    let Some(saved) = saves.get_mut(id).filter(|s| s.pending) else { return };
    let _counted = Counted::new(app);
    let Ok(meeting) = state.store.get(id) else { return };
    saved.pending = false;
    let result = state.store.dir(id).and_then(|dir| {
        if !saved.path.is_dir() {
            bail!("Không còn thấy thư mục đã lưu.");
        }
        copy(&dir, &saved.path, true)
    });
    match result {
        Ok(()) => saved.path = retitled(&saved.path, &folder_name(&meeting)),
        Err(e) => {
            saved.error = Some(format!("{e:#}"));
            report("complete saved copy", e);
        }
    }
    drop(saves);
    emit(app, "meeting:updated", &meeting);
}

/// Claude names the meeting in its recap. A folder that is open elsewhere keeps its old name.
fn retitled(path: &Path, name: &str) -> PathBuf {
    let new = path.with_file_name(name);
    if new != path && fs::symlink_metadata(&new).is_err() && fs::rename(path, &new).is_ok() { new } else { path.to_path_buf() }
}

/// `2026-12-30 14-05 Title`: sorts by date, and is valid on both systems.
fn folder_name(m: &Meeting) -> String {
    let when = DateTime::parse_from_rfc3339(&m.started_at).map_or_else(|_| m.id.clone(), |t| t.format("%Y-%m-%d %H-%M").to_string());
    let title: String = m.title.chars().filter(|c| !c.is_control()).take(60).collect();
    files::windows_name(format!("{when} {}", title.trim()).trim())
}

fn new_folder(parent: &Path, name: &str) -> Result<PathBuf> {
    let mut path = parent.join(name);
    let mut n = 1;
    while let Err(e) = fs::create_dir(&path) {
        if e.kind() != ErrorKind::AlreadyExists {
            return Err(e).context("Không tạo được thư mục ở nơi đã chọn");
        }
        n += 1;
        path = parent.join(format!("{name} ({n})"));
    }
    Ok(path)
}

/// Copies what the user would want: video, transcript, recap, screenshots and the files Claude made.
fn copy(meeting: &Path, to: &Path, with_recap: bool) -> Result<()> {
    let mut found: Vec<PathBuf> = ["video.mp4", "transcript.md"].map(PathBuf::from).into();
    if with_recap {
        found.push("recap.md".into());
        found.extend(files::snapshot(meeting).into_keys().filter(|f| f != Path::new("capture.log")));
    }
    let shots = fs::read_dir(meeting.join("shots")).into_iter().flatten().flatten();
    found.extend(shots.map(|e| Path::new("shots").join(e.file_name())));
    for file in found {
        let (from, to) = (meeting.join(&file), to.join(&file));
        let Ok(meta) = fs::symlink_metadata(&from) else { continue };
        // The first pass already brought the video and the screenshots, which no longer change.
        let done = !file.ends_with("transcript.md") && fs::metadata(&to).is_ok_and(|t| t.len() == meta.len());
        if !meta.is_file() || done {
            continue;
        }
        let copied = to.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::copy(&from, &to));
        copied.with_context(|| format!("Không chép được {} vào thư mục đã chọn", file.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meeting(title: &str) -> Meeting {
        Meeting {
            id: "2026-12-30_14-05-09".into(),
            title: title.into(),
            started_at: "2026-12-30T14:05:09+07:00".into(),
            duration_sec: 1.0,
            status: MeetingStatus::Ready,
            error: None,
            has_video: true,
        }
    }

    #[test]
    fn folder_names_are_valid_on_both_systems() {
        assert_eq!(folder_name(&meeting("Họp A/B: chốt giá?")), "2026-12-30 14-05 Họp A_B_ chốt giá_");
        assert_eq!(folder_name(&meeting("../..")), "2026-12-30 14-05 .._");
        assert_eq!(folder_name(&meeting(" ")), "2026-12-30 14-05");
        assert!(folder_name(&meeting(&"ệ".repeat(300))).len() < 240);
    }

    #[test]
    fn saves_before_the_recap_and_completes_it_later() {
        let root = std::env::temp_dir().join(format!("recap-export-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (from, parent) = (root.join("m"), root.join("picked"));
        fs::create_dir_all(from.join("shots")).unwrap();
        fs::create_dir_all(from.join("out")).unwrap();
        fs::create_dir_all(&parent).unwrap();
        for name in ["video.mp4", "transcript.md", "recap.md", "shots/00-00-01.jpg", "out/a.xlsx", "meeting.json", "chat.json", "capture.log", ".renamed"] {
            fs::write(from.join(name), name).unwrap();
        }
        let to = new_folder(&parent, "x").unwrap();
        copy(&from, &to, false).unwrap();
        assert!(to.join("video.mp4").is_file() && !to.join("recap.md").exists());

        fs::write(from.join("transcript.md"), "TRANSCRIPT.MD").unwrap();
        copy(&from, &to, true).unwrap();
        assert_eq!(fs::read_to_string(to.join("transcript.md")).unwrap(), "TRANSCRIPT.MD");
        assert!(to.join("recap.md").is_file() && to.join("shots/00-00-01.jpg").is_file() && to.join("out/a.xlsx").is_file());
        for private in ["meeting.json", "chat.json", "capture.log", ".renamed"] {
            assert!(!to.join(private).exists(), "{private}");
        }

        // Nothing already there is overwritten: not by a second copy, not by the new title.
        assert_eq!(new_folder(&parent, "x").unwrap(), parent.join("x (2)"));
        assert_eq!(retitled(&to, "x (2)"), to);
        assert_eq!(retitled(&to, "y"), parent.join("y"));
        assert!(parent.join("y/video.mp4").is_file());
        fs::remove_dir_all(root).unwrap();
    }
}
