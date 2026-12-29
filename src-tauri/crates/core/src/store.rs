//! One folder per meeting: meeting.json, segments.jsonl (appended live), segments.raw.jsonl (as heard,
//! before echo removal), transcript.md, recap.md, chat.json, shots/HH-MM-SS.jpg, video.mp4. settings.json sits next to the `meetings` folder.
use crate::echo::remove_echo;
use crate::model::*;
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local};
use serde::Serialize;
use std::fs;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// A speaker going on longer than this (s) gets a new transcript line, so that its time stays useful.
const MAX_LINE: f64 = 45.0;

#[derive(Clone)]
pub struct Store {
    root: PathBuf,
    /// Serializes changes to segments.jsonl and chat.json between the clones.
    lock: Arc<Mutex<()>>,
}

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root.join("meetings"))?;
        Ok(Store { root: root.to_path_buf(), lock: Arc::default() })
    }

    pub fn dir(&self, id: &str) -> Result<PathBuf> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            bail!("Mã cuộc họp không hợp lệ: {id:?}");
        }
        Ok(self.root.join("meetings").join(id))
    }

    pub fn create(&self) -> Result<Meeting> {
        let now = Local::now();
        let stamp = now.format("%Y-%m-%d_%H-%M-%S").to_string();
        let mut id = stamp.clone();
        let mut n = 1;
        while let Err(e) = fs::create_dir(self.dir(&id)?) {
            if e.kind() != ErrorKind::AlreadyExists {
                return Err(e).context("Không tạo được thư mục cuộc họp");
            }
            n += 1;
            id = format!("{stamp}_{n}");
        }
        let m = Meeting {
            id,
            title: now.format("Cuộc họp %d/%m, %H:%M").to_string(),
            started_at: now.to_rfc3339(),
            duration_sec: 0.0,
            status: MeetingStatus::Recording,
            error: None,
            has_video: false,
        };
        self.save(&m)?;
        Ok(m)
    }

    /// Newest first.
    pub fn list(&self) -> Result<Vec<Meeting>> {
        let mut all: Vec<Meeting> = fs::read_dir(self.root.join("meetings"))?
            .filter_map(|e| self.get(e.ok()?.file_name().to_str()?).ok())
            .collect();
        all.sort_by(|a, b| (started(b), &b.id).cmp(&(started(a), &a.id)));
        Ok(all)
    }

    pub fn get(&self, id: &str) -> Result<Meeting> {
        let dir = self.dir(id)?;
        let bytes = fs::read(dir.join("meeting.json")).with_context(|| format!("Không đọc được cuộc họp {id}"))?;
        let mut m: Meeting = serde_json::from_slice(&bytes).with_context(|| format!("meeting.json của {id} bị hỏng"))?;
        m.id = id.to_string();
        m.has_video = dir.join("video.mp4").is_file();
        Ok(m)
    }

    pub fn save(&self, m: &Meeting) -> Result<()> {
        write_json(&self.dir(&m.id)?.join("meeting.json"), m)
    }

    pub fn detail(&self, id: &str, busy: bool) -> Result<MeetingDetail> {
        let meeting = self.get(id)?;
        let dir = self.dir(id)?;
        let mut shots: Vec<Shot> = fs::read_dir(dir.join("shots"))
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let name = e.ok()?.file_name().into_string().ok()?;
                Some(Shot {
                    at: shot_time(&name)?,
                    file: format!("shots/{name}"),
                    path: dir.join("shots").join(&name).to_string_lossy().into_owned(),
                })
            })
            .collect();
        shots.sort_by(|a, b| a.at.total_cmp(&b.at));
        Ok(MeetingDetail {
            segments: read_segments(&dir)?,
            recap: fs::read_to_string(dir.join("recap.md")).ok(),
            chat: read_chat(&dir).unwrap_or_default(),
            shots,
            video_path: meeting.has_video.then(|| dir.join("video.mp4").to_string_lossy().into_owned()),
            busy,
            meeting,
        })
    }

    pub fn append_segment(&self, id: &str, s: &Segment) -> Result<()> {
        let path = self.dir(id)?.join("segments.jsonl");
        let _guard = self.guard();
        let mut file = fs::OpenOptions::new().read(true).append(true).create(true).open(path)?;
        let mut line = Vec::new();
        // A crash may have left half a line: the new one must not be glued to it.
        if file.metadata()?.len() > 0 {
            let mut last = [0];
            file.seek(SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
            if last[0] != b'\n' {
                line.push(b'\n');
            }
        }
        serde_json::to_writer(&mut line, s)?;
        line.push(b'\n');
        file.write_all(&line)?;
        Ok(())
    }

    /// Removes echoes, rewrites segments.jsonl and writes transcript.md.
    pub fn finalize_transcript(&self, id: &str) -> Result<()> {
        let dir = self.dir(id)?;
        let _guard = self.guard();
        let raw = dir.join("segments.raw.jsonl");
        if !raw.exists() {
            match fs::read(dir.join("segments.jsonl")) {
                Ok(bytes) => write_atomic(&raw, &bytes)?,
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e).context("Không đọc được transcript"),
            }
        }
        let segments = remove_echo(read_segments(&dir)?);
        let mut jsonl = Vec::new();
        for s in &segments {
            serde_json::to_writer(&mut jsonl, s)?;
            jsonl.push(b'\n');
        }
        write_atomic(&dir.join("segments.jsonl"), &jsonl)?;
        write_atomic(&dir.join("transcript.md"), markdown(&segments).as_bytes())
    }

    pub fn append_chat(&self, id: &str, m: &ChatMessage) -> Result<()> {
        let dir = self.dir(id)?;
        let _guard = self.guard();
        let mut chat = read_chat(&dir)?;
        chat.push(m.clone());
        write_json(&dir.join("chat.json"), &chat)
    }

    /// The `# Title` line of recap.md, if any.
    pub fn recap_title(&self, id: &str) -> Option<String> {
        let recap = fs::read_to_string(self.dir(id).ok()?.join("recap.md")).ok()?;
        let title = recap.lines().find_map(|l| l.strip_prefix("# "))?.trim();
        (!title.is_empty()).then(|| title.to_string())
    }

    pub fn settings(&self) -> Settings {
        self.read_settings().unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        write_json(&self.root.join("settings.json"), s)
    }

    /// Deletes videos older than the retention setting.
    pub fn prune_videos(&self) -> Result<()> {
        // Unreadable settings are an error here: the default could delete videos the user chose to keep.
        let days = self.read_settings()?.video_retention_days;
        if days == 0 {
            return Ok(());
        }
        let limit = chrono::TimeDelta::days(days.into());
        for m in self.list()? {
            let old = started(&m).is_some_and(|t| Local::now().signed_duration_since(t) > limit);
            if old && m.has_video && m.status != MeetingStatus::Recording {
                fs::remove_file(self.dir(&m.id)?.join("video.mp4"))?;
            }
        }
        Ok(())
    }

    /// After a crash: meetings left in Recording/Transcribing get their transcript finalized; anything unfinished
    /// becomes RecapFailed with an explanation in Vietnamese. Returns the changed meetings.
    pub fn recover(&self) -> Result<Vec<Meeting>> {
        let mut changed = Vec::new();
        for mut m in self.list()? {
            let mut error = match m.status {
                MeetingStatus::Recording | MeetingStatus::Transcribing => {
                    "Ứng dụng bị gián đoạn khi đang ghi. Phần transcript đã có vẫn được giữ; bấm tạo lại recap.".to_string()
                }
                MeetingStatus::Recapping => "Việc viết recap bị gián đoạn. Transcript vẫn còn; bấm tạo lại recap.".to_string(),
                MeetingStatus::Ready | MeetingStatus::RecapFailed => continue,
            };
            if m.status != MeetingStatus::Recapping {
                if let Err(e) = self.finalize_transcript(&m.id) {
                    error = format!("Ứng dụng bị gián đoạn và chưa hoàn tất được transcript: {e}");
                }
                let end = read_segments(&self.dir(&m.id)?).unwrap_or_default().iter().fold(0.0, |a, s| s.end.max(a));
                m.duration_sec = m.duration_sec.max(end);
            }
            m.status = MeetingStatus::RecapFailed;
            m.error = Some(error);
            // One meeting that cannot be saved must not keep the others stuck.
            if self.save(&m).is_ok() {
                changed.push(m);
            }
        }
        Ok(changed)
    }

    fn read_settings(&self) -> Result<Settings> {
        match fs::read(self.root.join("settings.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("settings.json bị hỏng"),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e.into()),
        }
    }

    fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn started(m: &Meeting) -> Option<DateTime<chrono::FixedOffset>> {
    DateTime::parse_from_rfc3339(&m.started_at).ok()
}

/// Skips lines that do not parse, such as a last line cut off by a crash.
fn read_segments(dir: &Path) -> Result<Vec<Segment>> {
    match fs::read(dir.join("segments.jsonl")) {
        Ok(bytes) => Ok(bytes.split(|&b| b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).collect()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).context("Không đọc được transcript"),
    }
}

fn read_chat(dir: &Path) -> Result<Vec<ChatMessage>> {
    match fs::read(dir.join("chat.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).context("chat.json bị hỏng"),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// Seconds from the start of the recording, from a `HH-MM-SS.jpg` name.
fn shot_time(name: &str) -> Option<f64> {
    let parts: Vec<u32> = name.strip_suffix(".jpg")?.split('-').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [h, m, s] = parts[..] else { return None };
    Some(f64::from(h) * 3600.0 + f64::from(m) * 60.0 + f64::from(s))
}

/// One line per turn: consecutive sentences of a speaker are joined under the first one's time, for up to `MAX_LINE`.
fn markdown(segments: &[Segment]) -> String {
    let mut out = String::new();
    let mut line: Option<(Speaker, f64)> = None;
    for s in segments {
        if line.is_some_and(|(who, from)| who == s.speaker && s.start - from <= MAX_LINE) {
            out.push(' ');
        } else {
            if line.is_some() {
                out.push('\n');
            }
            line = Some((s.speaker, s.start));
            let t = s.start as u64;
            let time = match t / 3600 {
                0 => format!("{:02}:{:02}", t / 60, t % 60),
                h => format!("{h}:{:02}:{:02}", t / 60 % 60, t % 60),
            };
            let who = match s.speaker {
                Speaker::Me => "Tôi",
                Speaker::Others => "Người khác",
            };
            out += &format!("[{time}] {who}: ");
        }
        out += &s.text;
    }
    if line.is_some() {
        out.push('\n');
    }
    out
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(value)?)
}

/// Windows cannot replace a file while another program, often a virus scanner, has it open.
fn retry_busy(mut operation: impl FnMut() -> std::io::Result<()>, is_busy: impl Fn(&std::io::Error) -> bool) -> std::io::Result<()> {
    for wait in [20, 50, 100, 200, 400] {
        match operation() {
            Err(e) if is_busy(&e) => std::thread::sleep(std::time::Duration::from_millis(wait)),
            done => return done,
        }
    }
    operation()
}

/// Access denied, or a sharing violation.
fn is_busy(e: &std::io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32))
}

/// Writes a temporary file and renames it over `path`, so a crash never leaves half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_extension(format!("tmp-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let written = fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| retry_busy(|| fs::rename(&tmp, path), is_busy));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written.with_context(|| format!("Không ghi được {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn store(name: &str) -> (Tmp, Store) {
        let dir = std::env::temp_dir().join(format!("recap-core-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let s = Store::open(&dir).unwrap();
        (Tmp(dir), s)
    }
    fn seg(speaker: Speaker, start: f64, text: &str) -> Segment {
        Segment { start, end: start + 2.0, speaker, text: text.into() }
    }

    #[test]
    fn a_busy_file_is_tried_again_for_a_while() {
        let mut left = 3;
        let flaky = || {
            left -= 1;
            if left > 0 { Err(std::io::Error::other("busy")) } else { Ok(()) }
        };
        retry_busy(flaky, |_| true).unwrap();
        let mut calls = 0;
        let stuck = || {
            calls += 1;
            Err(std::io::Error::other("busy"))
        };
        assert!(retry_busy(stuck, |_| true).is_err());
        assert!((2..50).contains(&calls), "{calls}");
        let mut calls = 0;
        let broken = || {
            calls += 1;
            Err(std::io::Error::other("no space"))
        };
        assert!(retry_busy(broken, |_| false).is_err());
        assert_eq!(calls, 1);
    }

    #[test]
    fn rejects_unsafe_ids() {
        let (_t, s) = store("ids");
        for id in ["", "..", "../x", "a/b", "/etc", "a b", "a.b", "a\\b"] {
            assert!(s.dir(id).is_err(), "{id:?}");
            assert!(s.get(id).is_err(), "{id:?}");
            assert!(s.detail(id, false).is_err(), "{id:?}");
            assert!(s.append_segment(id, &seg(Speaker::Me, 0.0, "x")).is_err(), "{id:?}");
            assert!(s.finalize_transcript(id).is_err(), "{id:?}");
            assert!(s.append_chat(id, &ChatMessage { role: "user".into(), text: "x".into(), ..Default::default() }).is_err());
            assert_eq!(s.recap_title(id), None);
        }
        assert!(s.dir("2026-12-29_14-30-05").is_ok());
    }

    #[test]
    fn creates_and_lists_newest_first_skipping_broken_folders() {
        let (t, s) = store("list");
        let mut a = s.create().unwrap();
        let b = s.create().unwrap();
        assert_ne!(a.id, b.id);
        assert!(a.title.starts_with("Cuộc họp ") && a.title.contains(", "), "{}", a.title);
        assert_eq!(a.status, MeetingStatus::Recording);
        a.started_at = "2020-01-01T10:00:00+07:00".into();
        s.save(&a).unwrap();
        fs::create_dir_all(t.0.join("meetings/broken")).unwrap();
        fs::write(t.0.join("meetings/broken/meeting.json"), "{").unwrap();
        let ids: Vec<_> = s.list().unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, [b.id, a.id]);
    }

    #[test]
    fn writes_transcript_with_timestamps_and_merged_speakers() {
        let (_t, s) = store("md");
        let id = s.create().unwrap().id;
        for x in [
            seg(Speaker::Others, 3760.0, "Hẹn tuần sau."),
            seg(Speaker::Me, 900.0, "Cảm ơn mọi người."),
            seg(Speaker::Me, 760.9, "Chào mọi người."),
            seg(Speaker::Me, 765.0, "Mình bắt đầu nhé."),
            seg(Speaker::Others, 800.0, "Vâng ạ, em nghe rõ."),
        ] {
            s.append_segment(&id, &x).unwrap();
        }
        s.finalize_transcript(&id).unwrap();
        let md = fs::read_to_string(s.dir(&id).unwrap().join("transcript.md")).unwrap();
        assert_eq!(md, "[12:40] Tôi: Chào mọi người. Mình bắt đầu nhé.\n[13:20] Người khác: Vâng ạ, em nghe rõ.\n[15:00] Tôi: Cảm ơn mọi người.\n[1:02:40] Người khác: Hẹn tuần sau.\n");
        assert_eq!(s.detail(&id, false).unwrap().segments[0].start, 760.9);
    }

    #[test]
    fn starts_a_new_line_when_one_speaker_goes_on_for_more_than_45_seconds() {
        let (_t, s) = store("long");
        let id = s.create().unwrap().id;
        for (at, text) in [(10.0, "a"), (40.0, "b"), (55.0, "c"), (56.0, "d"), (90.0, "e"), (102.0, "f")] {
            s.append_segment(&id, &seg(Speaker::Others, at, text)).unwrap();
        }
        s.finalize_transcript(&id).unwrap();
        let md = fs::read_to_string(s.dir(&id).unwrap().join("transcript.md")).unwrap();
        assert_eq!(md, "[00:10] Người khác: a b c\n[00:56] Người khác: d e\n[01:42] Người khác: f\n");
    }

    #[test]
    fn keeps_the_unfiltered_segments_once() {
        let (_t, s) = store("raw");
        let id = s.create().unwrap().id;
        s.append_segment(&id, &seg(Speaker::Others, 1.0, "Chốt lịch phát hành nhé.")).unwrap();
        s.append_segment(&id, &seg(Speaker::Me, 1.2, "chốt lịch phát hành nhé")).unwrap();
        let dir = s.dir(&id).unwrap();
        let original = fs::read(dir.join("segments.jsonl")).unwrap();
        s.finalize_transcript(&id).unwrap();
        s.finalize_transcript(&id).unwrap();
        assert_eq!(s.detail(&id, false).unwrap().segments.len(), 1);
        assert_eq!(fs::read(dir.join("segments.raw.jsonl")).unwrap(), original);
    }

    #[test]
    fn survives_a_half_written_line() {
        let (_t, s) = store("jsonl");
        let id = s.create().unwrap().id;
        s.append_segment(&id, &seg(Speaker::Me, 1.0, "một")).unwrap();
        let path = s.dir(&id).unwrap().join("segments.jsonl");
        let mut bytes = fs::read(&path).unwrap();
        bytes.extend_from_slice(b"{\"start\":5,\"text\":\"c\xc3");
        fs::write(&path, bytes).unwrap();
        assert_eq!(s.detail(&id, false).unwrap().segments.len(), 1);
        s.append_segment(&id, &seg(Speaker::Me, 9.0, "hai")).unwrap();
        let texts: Vec<_> = s.detail(&id, false).unwrap().segments.into_iter().map(|x| x.text).collect();
        assert_eq!(texts, ["một", "hai"]);
    }

    #[test]
    fn detail_reads_shots_video_chat_and_recap_title() {
        let (_t, s) = store("detail");
        let id = s.create().unwrap().id;
        let dir = s.dir(&id).unwrap();
        fs::create_dir_all(dir.join("shots")).unwrap();
        for f in ["01-02-03.jpg", "00-18-22.jpg", "note.txt"] {
            fs::write(dir.join("shots").join(f), "").unwrap();
        }
        fs::write(dir.join("video.mp4"), "").unwrap();
        fs::write(dir.join("recap.md"), "\n# Chốt lịch phát hành\n\n## Việc\n").unwrap();
        for t in ["a", "b"] {
            s.append_chat(&id, &ChatMessage { role: "user".into(), text: t.into(), ..Default::default() }).unwrap();
        }
        let d = s.detail(&id, true).unwrap();
        assert_eq!(d.shots.iter().map(|x| (x.at, x.file.as_str())).collect::<Vec<_>>(), [(1102.0, "shots/00-18-22.jpg"), (3723.0, "shots/01-02-03.jpg")]);
        assert!(d.busy && d.meeting.has_video && d.video_path.is_some());
        assert_eq!(d.chat.len(), 2);
        assert_eq!(s.recap_title(&id).as_deref(), Some("Chốt lịch phát hành"));
    }

    #[test]
    fn recover_finalizes_interrupted_meetings_and_leaves_finished_ones() {
        let (_t, s) = store("recover");
        let mut made = Vec::new();
        for status in [MeetingStatus::Recording, MeetingStatus::Transcribing, MeetingStatus::Recapping, MeetingStatus::Ready, MeetingStatus::RecapFailed] {
            let mut m = s.create().unwrap();
            m.status = status;
            s.save(&m).unwrap();
            s.append_segment(&m.id, &seg(Speaker::Me, 40.0, "còn đây")).unwrap();
            made.push(m.id);
        }
        let changed = s.recover().unwrap();
        assert_eq!(changed.len(), 3);
        for (i, id) in made[..3].iter().enumerate() {
            let m = s.get(id).unwrap();
            assert_eq!(m.status, MeetingStatus::RecapFailed);
            assert!(m.error.unwrap().contains("bị gián đoạn"));
            // The transcript of a meeting already at the recap stage is left alone.
            assert_eq!(s.dir(id).unwrap().join("transcript.md").exists(), i < 2);
        }
        assert_eq!(s.get(&made[0]).unwrap().duration_sec, 42.0);
        assert_eq!(s.get(&made[3]).unwrap().status, MeetingStatus::Ready);
    }

    #[test]
    fn prunes_only_old_videos_and_nothing_when_settings_are_unreadable() {
        let (t, s) = store("prune");
        assert_eq!(s.settings().video_retention_days, 14);
        let mut old = s.create().unwrap();
        old.started_at = "2020-01-01T10:00:00+07:00".into();
        old.status = MeetingStatus::Ready;
        s.save(&old).unwrap();
        let new = s.create().unwrap();
        let video = |id: &str| s.dir(id).unwrap().join("video.mp4");
        fs::write(video(&old.id), "").unwrap();
        fs::write(video(&new.id), "").unwrap();
        fs::write(t.0.join("settings.json"), "{").unwrap();
        assert!(s.prune_videos().is_err());
        assert!(video(&old.id).exists());
        s.save_settings(&Settings { glossary: "Tauri".into(), video_retention_days: 0, ..Default::default() }).unwrap();
        s.prune_videos().unwrap();
        assert!(video(&old.id).exists());
        s.save_settings(&Settings { glossary: "Tauri".into(), video_retention_days: 14, ..Default::default() }).unwrap();
        assert_eq!(s.settings().glossary, "Tauri");
        s.prune_videos().unwrap();
        assert!(!video(&old.id).exists() && video(&new.id).exists());
    }
}

#[cfg(test)]
mod compatibility {
    use super::*;

    #[test]
    fn data_written_before_the_full_chat_still_reads() {
        let root = std::env::temp_dir().join(format!("recap-core-old-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let id = store.create().unwrap().id;
        fs::write(store.dir(&id).unwrap().join("chat.json"), r#"[{"role":"assistant","text":"chào","at":""}]"#).unwrap();
        fs::write(root.join("settings.json"), r#"{"glossary":"x","videoRetentionDays":3}"#).unwrap();
        let chat = store.detail(&id, false).unwrap().chat;
        assert!(chat.len() == 1 && chat[0].steps.is_empty() && chat[0].files.is_empty() && chat[0].attachments.is_empty());
        let settings = store.settings();
        assert_eq!((settings.video_retention_days, settings.chat_model, settings.chat_mode), (3, ChatModel::Default, ChatMode::Edits));
        fs::remove_dir_all(root).unwrap();
    }
}
