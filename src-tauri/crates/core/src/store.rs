//! One folder per meeting: meeting.json, segments.jsonl (appended live), segments.raw.jsonl (as heard,
//! before echo removal), transcript.md, recap.md, chat.json, shots/HH-MM-SS.jpg, video.mp4 (or
//! audio.m4a for an imported audio file). settings.json sits next to the `meetings` folder.
use crate::echo::remove_echo;
use crate::languages::Language;
use crate::model::*;
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local};
use recap_lang::{Lang, tr, trf};
use serde::Serialize;
use std::fs;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// A speaker going on longer than this (s) gets a new transcript line, so that its time stays useful.
const MAX_LINE: f64 = 45.0;
/// The same where nobody is told apart, and no change of speaker starts a new line.
const MAX_UNNAMED_LINE: f64 = 20.0;

#[derive(Clone)]
pub struct Store {
    root: PathBuf,
    /// Serializes changes to segments.jsonl, chat.json and settings.json between the clones.
    lock: Arc<Mutex<()>>,
}

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root.join("meetings"))?;
        Ok(Store { root: root.to_path_buf(), lock: Arc::default() })
    }

    pub fn dir(&self, id: &str) -> Result<PathBuf> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            bail!(trf!("Not a valid meeting id: {id:?}", "Mã cuộc họp không hợp lệ: {id:?}"));
        }
        Ok(self.root.join("meetings").join(id))
    }

    pub fn create(&self, language: &Language) -> Result<Meeting> {
        self.create_with(language, |_| {})
    }

    /// `change` completes the meeting before it is first saved.
    pub fn create_with(&self, language: &Language, change: impl FnOnce(&mut Meeting)) -> Result<Meeting> {
        let now = Local::now();
        let stamp = now.format("%Y-%m-%d_%H-%M-%S").to_string();
        let mut id = stamp.clone();
        let mut n = 1;
        while let Err(e) = fs::create_dir(self.dir(&id)?) {
            if e.kind() != ErrorKind::AlreadyExists {
                return Err(e).context(tr!("Could not create the meeting's folder", "Không tạo được thư mục cuộc họp"));
            }
            n += 1;
            id = format!("{stamp}_{n}");
        }
        // recap-claude names its sessions the same way.
        let title = match Lang::from_locale(language.code) {
            Lang::En => "Meeting %b %-d, %H:%M",
            Lang::Vi => "Cuộc họp %d/%m, %H:%M",
        };
        let mut m = Meeting {
            id,
            title: now.format(title).to_string(),
            started_at: now.to_rfc3339(),
            duration_sec: 0.0,
            status: MeetingStatus::Recording,
            error: None,
            has_video: false,
            has_audio: false,
            media_kind: MediaKind::Video,
            imported_at: None,
            language: language.code.into(),
            measured: Measured::default(),
        };
        change(&mut m);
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
        let bytes = fs::read(dir.join("meeting.json")).with_context(|| trf!("Could not read the meeting {id}", "Không đọc được cuộc họp {id}"))?;
        let mut m: Meeting = serde_json::from_slice(&bytes).with_context(|| trf!("The meeting.json of {id} is damaged", "meeting.json của {id} bị hỏng"))?;
        m.id = id.to_string();
        m.has_video = dir.join("video.mp4").is_file();
        m.has_audio = dir.join("audio.m4a").is_file();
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
        let segments = read_segments(&dir)?;
        let size = |path: &Path| fs::metadata(path).map_or(0, |m| m.len());
        let measurements = Measurements {
            measured: meeting.measured.clone(),
            // Before the transcript is finished, it still has echoes of the others under "me".
            speaking: if matches!(meeting.status, MeetingStatus::Recording | MeetingStatus::Transcribing) { None } else { Speaking::of(&segments) },
            disk: Disk {
                media_bytes: ["video.mp4", "audio.m4a"].iter().map(|name| size(&dir.join(name))).sum(),
                shots_bytes: shots.iter().map(|s| size(Path::new(&s.path))).sum(),
            },
        };
        Ok(MeetingDetail {
            segments,
            recap: fs::read_to_string(dir.join("recap.md")).ok(),
            chat: read_chat(&dir).unwrap_or_default(),
            shots,
            video_path: meeting.has_video.then(|| dir.join("video.mp4").to_string_lossy().into_owned()),
            audio_path: meeting.has_audio.then(|| dir.join("audio.m4a").to_string_lossy().into_owned()),
            busy,
            measurements,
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
        let language = self.get(id)?.language;
        let _guard = self.guard();
        let raw = dir.join("segments.raw.jsonl");
        if !raw.exists() {
            match fs::read(dir.join("segments.jsonl")) {
                Ok(bytes) => write_atomic(&raw, &bytes)?,
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e).context(tr!("Could not read the transcript", "Không đọc được transcript")),
            }
        }
        let segments = remove_echo(read_segments(&dir)?);
        let mut jsonl = Vec::new();
        for s in &segments {
            serde_json::to_writer(&mut jsonl, s)?;
            jsonl.push(b'\n');
        }
        write_atomic(&dir.join("segments.jsonl"), &jsonl)?;
        write_atomic(&dir.join("transcript.md"), markdown(&segments, Lang::from_locale(&language)).as_bytes())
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

    /// For looking something up. What is saved again has to come from `read_settings`.
    pub fn settings(&self) -> Settings {
        self.read_settings().unwrap_or_default()
    }

    /// Changes some settings and leaves the others as they are on disk. Returns them all. Fails when they cannot be
    /// read, rather than replacing them with the defaults.
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<Settings> {
        let _guard = self.guard();
        let mut settings = self.read_settings()?;
        change(&mut settings);
        write_json(&self.root.join("settings.json"), &settings)?;
        Ok(settings)
    }

    /// Starts over when settings.json is damaged, and keeps it as settings.json.bad. Does nothing when it can be read.
    pub fn reset_settings(&self) -> Result<()> {
        let _guard = self.guard();
        let path = self.root.join("settings.json");
        // Only a file that was read and makes no sense is given up on.
        if self.read_settings().is_ok() || serde_json::from_slice::<Settings>(&fs::read(&path)?).is_ok() {
            return Ok(());
        }
        fs::copy(&path, path.with_extension("json.bad"))?;
        // How long to keep videos is no longer known: none is deleted until the user chooses again.
        write_json(&path, &Settings { video_retention_days: 0, ..Default::default() })
    }

    /// Deletes videos older than the retention setting, counted from the day an imported one was imported.
    /// Only ever the app's own copy: the user's file is somewhere else.
    pub fn prune_videos(&self) -> Result<()> {
        // Unreadable settings are an error here: the default could delete videos the user chose to keep.
        let days = self.read_settings()?.video_retention_days;
        if days == 0 {
            return Ok(());
        }
        let limit = chrono::TimeDelta::days(days.into());
        for m in self.list()? {
            let since = m.imported_at.as_deref().map_or_else(|| started(&m), |t| DateTime::parse_from_rfc3339(t).ok());
            let old = since.is_some_and(|t| Local::now().signed_duration_since(t) > limit);
            if old && m.has_video && m.status != MeetingStatus::Recording {
                fs::remove_file(self.dir(&m.id)?.join("video.mp4"))?;
            }
        }
        Ok(())
    }

    /// After a crash: meetings left in Recording/Transcribing get their transcript finalized; anything unfinished
    /// becomes RecapFailed with an explanation. Returns the changed meetings.
    /// `put_back`: returns the recap that an interrupted run was replacing to a meeting's folder, and whether there was one.
    /// A half-done import is removed instead: the user still has the file, and a part of it must not pass for the whole.
    pub fn recover(&self, put_back: impl Fn(&Path) -> bool) -> Result<Vec<Meeting>> {
        let mut changed = Vec::new();
        for mut m in self.list()? {
            if m.imported_at.is_some() && m.status == MeetingStatus::Transcribing && fs::remove_dir_all(self.dir(&m.id)?).is_ok() {
                continue;
            }
            let mut error = match m.status {
                MeetingStatus::Recording | MeetingStatus::Transcribing => {
                    tr!(
                        "The app was interrupted while recording. The transcript up to that point is saved, so you can still write the recap.",
                        "Ứng dụng bị gián đoạn khi đang ghi. Phần transcript đã có vẫn được giữ; bấm tạo lại recap."
                    )
                    .to_string()
                }
                MeetingStatus::Recapping => tr!(
                    "The recap was interrupted. The transcript is still here, so you can write the recap again.",
                    "Việc viết recap bị gián đoạn. Transcript vẫn còn; bấm tạo lại recap."
                )
                .to_string(),
                // The recap could not be put back when the run failed, on a full disk for one.
                MeetingStatus::RecapFailed => {
                    put_back(&self.dir(&m.id)?);
                    continue;
                }
                MeetingStatus::Ready => continue,
            };
            if m.status == MeetingStatus::Recapping {
                // Else nobody knows whether the recap there is still the one the numbers are about.
                if !put_back(&self.dir(&m.id)?) {
                    m.measured.recap = None;
                }
            } else {
                if let Err(e) = self.finalize_transcript(&m.id) {
                    error = trf!(
                        "The app was interrupted and the transcript could not be finished: {e}",
                        "Ứng dụng bị gián đoạn và chưa hoàn tất được transcript: {e}"
                    );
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

    pub fn read_settings(&self) -> Result<Settings> {
        match fs::read(self.root.join("settings.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes).context(tr!("settings.json is damaged", "settings.json bị hỏng")),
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
        Err(e) => Err(e).context(tr!("Could not read the transcript", "Không đọc được transcript")),
    }
}

fn read_chat(dir: &Path) -> Result<Vec<ChatMessage>> {
    match fs::read(dir.join("chat.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).context(tr!("chat.json is damaged", "chat.json bị hỏng")),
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

/// One line per turn, with the speaker named in Vietnamese or English: consecutive sentences of a speaker are joined under
/// the first one's time, for a limited time. Without a name when nobody can tell.
fn markdown(segments: &[Segment], language: Lang) -> String {
    let mut out = String::new();
    let mut line: Option<(Speaker, f64)> = None;
    for s in segments {
        let max = if s.speaker == Speaker::Unknown { MAX_UNNAMED_LINE } else { MAX_LINE };
        if line.is_some_and(|(who, from)| who == s.speaker && s.start - from <= max) {
            // Chinese and Japanese have no space after a full stop.
            if !out.ends_with(['。', '？', '！']) {
                out.push(' ');
            }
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
            let who = match (s.speaker, language) {
                (Speaker::Me, Lang::En) => "Me: ",
                (Speaker::Me, Lang::Vi) => "Tôi: ",
                (Speaker::Others, Lang::En) => "Others: ",
                (Speaker::Others, Lang::Vi) => "Người khác: ",
                (Speaker::Unknown, _) => "",
            };
            out += &format!("[{time}] {who}");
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
    written.with_context(|| trf!("Could not write {}", "Không ghi được {}", path.display()))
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

    fn speech(code: &str) -> &'static Language {
        crate::languages::find(code).unwrap()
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
        let mut a = s.create(speech("vi")).unwrap();
        let b = s.create(speech("vi")).unwrap();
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
        let id = s.create(speech("vi")).unwrap().id;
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
    fn an_english_meeting_is_named_and_transcribed_in_english() {
        let (_t, s) = store("english");
        let m = s.create(speech("en")).unwrap();
        assert!(m.title.starts_with("Meeting ") && m.title.is_ascii() && m.title.contains(", "), "{}", m.title);
        s.append_segment(&m.id, &seg(Speaker::Me, 1.0, "Hi all.")).unwrap();
        s.append_segment(&m.id, &seg(Speaker::Others, 5.0, "Hello.")).unwrap();
        s.finalize_transcript(&m.id).unwrap();
        let md = fs::read_to_string(s.dir(&m.id).unwrap().join("transcript.md")).unwrap();
        assert_eq!(md, "[00:01] Me: Hi all.\n[00:05] Others: Hello.\n");
        assert_eq!(s.get(&m.id).unwrap().language, "en");
    }

    #[test]
    fn a_meeting_in_any_other_language_has_the_english_words_around_it() {
        let (t, s) = store("chinese");
        let m = s.create(speech("zh-Hans")).unwrap();
        assert!(m.title.starts_with("Meeting "), "{}", m.title);
        for (at, text) in [(1.0, "大家好。"), (3.0, "我们开始吧。")] {
            s.append_segment(&m.id, &seg(Speaker::Me, at, text)).unwrap();
        }
        s.finalize_transcript(&m.id).unwrap();
        let md = fs::read_to_string(s.dir(&m.id).unwrap().join("transcript.md")).unwrap();
        assert_eq!(md, "[00:01] Me: 大家好。我们开始吧。\n");
        // One that a later version wrote is still listed and can be read.
        let path = t.0.join("meetings").join(&m.id).join("meeting.json");
        fs::write(&path, fs::read_to_string(&path).unwrap().replace("zh-Hans", "xx")).unwrap();
        assert_eq!(s.list().unwrap()[0].language, "xx");
        s.finalize_transcript(&m.id).unwrap();
    }

    #[test]
    fn any_language_with_a_model_can_be_the_meetings_setting() {
        let (t, s) = store("codes");
        for (saved, read) in [("uz-Cyrl", Some("uz-Cyrl")), ("fr", Some("fr")), ("xx", None)] {
            fs::write(t.0.join("settings.json"), format!(r#"{{"meetingLanguage":"{saved}"}}"#)).unwrap();
            assert_eq!(s.settings().meeting_language.as_deref(), read);
        }
    }

    #[test]
    fn changing_one_setting_keeps_the_others() {
        let (t, s) = store("settings");
        s.update_settings(|x| x.meeting_language = Some("en".into())).unwrap();
        s.update_settings(|x| x.ask_language = false).unwrap();
        s.update_settings(|x| x.save_folder = Some("/x".into())).unwrap();
        assert_eq!((s.settings().meeting_language.as_deref(), s.settings().save_folder.as_deref()), (Some("en"), Some("/x")));
        assert!(!s.settings().ask_language);
        let json = fs::read_to_string(t.0.join("settings.json")).unwrap();
        assert!(json.contains(r#""meetingLanguage": "en""#) && json.contains(r#""language": null"#) && json.contains(r#""askLanguage": false"#), "{json}");
    }

    #[test]
    fn settings_from_before_the_updater_still_load_and_look_for_updates() {
        let (t, s) = store("settings-old");
        fs::write(t.0.join("settings.json"), r#"{"glossary":"PO","videoRetentionDays":0,"askLanguage":false}"#).unwrap();
        let old = s.read_settings().unwrap();
        assert_eq!((old.glossary.as_str(), old.video_retention_days, old.ask_language, old.auto_update), ("PO", 0, false, true));
        s.update_settings(|x| x.auto_update = false).unwrap();
        assert!(!s.read_settings().unwrap().auto_update);
        assert!(fs::read_to_string(t.0.join("settings.json")).unwrap().contains(r#""autoUpdate": false"#));
    }

    #[test]
    fn unreadable_settings_are_never_replaced_by_a_change() {
        let (t, s) = store("settings-damaged");
        let path = t.0.join("settings.json");
        fs::write(&path, r#"{"glossary":"Tauri","videoRetentionDays":0"#).unwrap();
        assert!(s.update_settings(|x| x.meeting_language = Some("en".into())).is_err());
        assert!(s.read_settings().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"glossary":"Tauri","videoRetentionDays":0"#);
        // Not a file at all: reading fails for another reason than what is in it.
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(s.update_settings(|x| x.ask_language = false).is_err());
        assert!(s.reset_settings().is_err());
        assert!(path.is_dir() && !t.0.join("settings.json.bad").exists());
    }

    #[test]
    fn starting_over_keeps_the_damaged_file_and_every_video() {
        let (t, s) = store("settings-reset");
        let mut old = s.create(speech("en")).unwrap();
        old.started_at = "2020-01-01T10:00:00+07:00".into();
        old.status = MeetingStatus::Ready;
        s.save(&old).unwrap();
        let video = s.dir(&old.id).unwrap().join("video.mp4");
        fs::write(&video, "").unwrap();
        fs::write(t.0.join("settings.json"), "{").unwrap();
        s.reset_settings().unwrap();
        assert_eq!(fs::read_to_string(t.0.join("settings.json.bad")).unwrap(), "{");
        s.update_settings(|x| x.glossary = "Tauri".into()).unwrap();
        s.prune_videos().unwrap();
        assert!(video.exists());
        // Nothing to give up on now.
        s.reset_settings().unwrap();
        assert_eq!(s.settings().glossary, "Tauri");
        assert_eq!(fs::read_to_string(t.0.join("settings.json.bad")).unwrap(), "{");
        s.update_settings(|x| x.video_retention_days = 14).unwrap();
        s.prune_videos().unwrap();
        assert!(!video.exists());
    }

    #[test]
    fn an_unknown_language_does_not_take_the_other_settings_with_it() {
        let (t, s) = store("settings-unknown");
        let json = r#"{"glossary":"Tauri","videoRetentionDays":0,"language":"fr","meetingLanguage":7,"askLanguage":false}"#;
        fs::write(t.0.join("settings.json"), json).unwrap();
        let read = s.read_settings().unwrap();
        assert_eq!((read.glossary.as_str(), read.video_retention_days, read.ask_language), ("Tauri", 0, false));
        assert_eq!((read.language, read.meeting_language), (None, None));
    }

    #[test]
    fn starts_a_new_line_when_one_speaker_goes_on_for_more_than_45_seconds() {
        let (_t, s) = store("long");
        let id = s.create(speech("vi")).unwrap().id;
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
        let id = s.create(speech("vi")).unwrap().id;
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
        let id = s.create(speech("vi")).unwrap().id;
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
        let id = s.create(speech("vi")).unwrap().id;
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
            let mut m = s.create(speech("vi")).unwrap();
            m.status = status;
            s.save(&m).unwrap();
            s.append_segment(&m.id, &seg(Speaker::Me, 40.0, "còn đây")).unwrap();
            made.push(m.id);
        }
        let changed = s.recover(|_| false).unwrap();
        assert_eq!(changed.len(), 3);
        for (i, id) in made[..3].iter().enumerate() {
            let m = s.get(id).unwrap();
            assert_eq!(m.status, MeetingStatus::RecapFailed);
            assert!(m.error.unwrap().contains("interrupted"));
            // The transcript of a meeting already at the recap stage is left alone.
            assert_eq!(s.dir(id).unwrap().join("transcript.md").exists(), i < 2);
        }
        assert_eq!(s.get(&made[0]).unwrap().duration_sec, 42.0);
        assert_eq!(s.get(&made[3]).unwrap().status, MeetingStatus::Ready);
    }

    fn recap_run() -> RecapRun {
        let tokens = Tokens { input: 8, cache_read: 33_401, cache_write: 9_010, output: 1_352 };
        let run = ClaudeRun { seconds: 41.5, model: Some("claude-opus-5-6".into()), effort: None, tokens: Some(tokens) };
        RecapRun { run, screenshots: 3, note: None }
    }

    #[test]
    fn measurements_are_kept_with_the_meeting_and_the_rest_is_worked_out() {
        let (_t, s) = store("measured");
        let mut m = s.create(speech("en")).unwrap();
        let dir = s.dir(&m.id).unwrap();
        for x in [seg(Speaker::Me, 0.0, "a"), seg(Speaker::Others, 2.0, "b"), seg(Speaker::Others, 5.5, "c"), Segment { end: 8.0, ..seg(Speaker::Me, 9.0, "d") }] {
            s.append_segment(&m.id, &x).unwrap();
        }
        fs::create_dir(dir.join("shots")).unwrap();
        for (file, bytes) in [("video.mp4", 1000), ("shots/00-00-01.jpg", 30), ("shots/00-00-09.jpg", 12), ("shots/other.txt", 500)] {
            fs::write(dir.join(file), vec![0; bytes]).unwrap();
        }
        assert_eq!(s.detail(&m.id, false).unwrap().measurements.speaking, None, "still recording");
        m.status = MeetingStatus::Ready;
        m.measured = Measured { transcript_sec: Some(12.3), recap: Some(recap_run()) };
        s.save(&m).unwrap();
        assert_eq!(s.get(&m.id).unwrap().measured, m.measured);
        let json = serde_json::to_value(s.detail(&m.id, false).unwrap()).unwrap();
        assert_eq!(json["measurements"], serde_json::json!({
            "transcriptSec": 12.3,
            "recap": {
                "seconds": 41.5, "model": "claude-opus-5-6", "effort": null, "screenshots": 3, "note": null,
                "tokens": { "input": 8, "cacheRead": 33401, "cacheWrite": 9010, "output": 1352 }
            },
            "speaking": { "me": 2.0, "others": 4.0 },
            "disk": { "mediaBytes": 1000, "shotsBytes": 42 }
        }));
        assert_eq!(Speaking::of(&[seg(Speaker::Unknown, 0.0, "a")]), None);
        assert_eq!(Speaking::of(&[]), None);
    }

    #[test]
    fn an_interrupted_recap_leaves_no_numbers_of_an_earlier_one() {
        let (_t, s) = store("measured-crash");
        let made = |status| s.create_with(speech("en"), |m| (m.status, m.measured) = (status, Measured { transcript_sec: Some(3.0), recap: Some(recap_run()) })).unwrap().id;
        let (cut, whole) = (made(MeetingStatus::Recapping), made(MeetingStatus::Ready));
        let back = made(MeetingStatus::Recapping);
        let folder = s.dir(&back).unwrap();
        s.recover(|dir| dir == folder).unwrap();
        assert_eq!(s.get(&back).unwrap().measured.recap, Some(recap_run()), "the earlier recap is there again");
        assert_eq!(s.get(&cut).unwrap().measured, Measured { transcript_sec: Some(3.0), recap: None });
        assert_eq!(s.get(&whole).unwrap().measured.recap, Some(recap_run()));
        // One that could not be put back when its run failed gets another chance; a finished one is left alone.
        let asked = std::cell::RefCell::new(Vec::new());
        assert!(s.recover(|dir| { asked.borrow_mut().push(dir.to_path_buf()); true }).unwrap().is_empty());
        let mut expected = vec![folder, s.dir(&cut).unwrap()];
        expected.sort();
        asked.borrow_mut().sort();
        assert_eq!(*asked.borrow(), expected);
    }

    #[test]
    fn an_imported_file_names_nobody() {
        let (_t, s) = store("unknown");
        let id = s.create_with(speech("vi"), |m| m.media_kind = MediaKind::Audio).unwrap().id;
        for (at, text) in [(1.0, "Chào mọi người."), (3.0, "Em nghe rõ."), (25.0, "Hẹn tuần sau.")] {
            s.append_segment(&id, &seg(Speaker::Unknown, at, text)).unwrap();
        }
        s.finalize_transcript(&id).unwrap();
        let dir = s.dir(&id).unwrap();
        assert_eq!(fs::read_to_string(dir.join("transcript.md")).unwrap(), "[00:01] Chào mọi người. Em nghe rõ.\n[00:25] Hẹn tuần sau.\n");
        assert!(fs::read_to_string(dir.join("segments.jsonl")).unwrap().contains(r#""speaker":"unknown""#));
        fs::write(dir.join("audio.m4a"), "").unwrap();
        let d = s.detail(&id, false).unwrap();
        assert!(d.meeting.has_audio && !d.meeting.has_video && d.audio_path.unwrap().ends_with("audio.m4a") && d.video_path.is_none());
    }

    #[test]
    fn a_half_done_import_is_gone_after_a_crash_and_a_finished_one_is_not() {
        let (_t, s) = store("import-crash");
        let import = |status| s.create_with(speech("en"), |m| (m.status, m.imported_at) = (status, Some(Local::now().to_rfc3339()))).unwrap().id;
        let (half, recapping) = (import(MeetingStatus::Transcribing), import(MeetingStatus::Recapping));
        s.append_segment(&half, &seg(Speaker::Unknown, 1.0, "Hello.")).unwrap();
        let changed: Vec<_> = s.recover(|_| false).unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(changed, [recapping.clone()]);
        assert!(!s.dir(&half).unwrap().exists());
        assert_eq!(s.get(&recapping).unwrap().status, MeetingStatus::RecapFailed);
    }

    #[test]
    fn an_old_file_imported_today_keeps_its_video() {
        let (_t, s) = store("prune-import");
        let import = |imported: &str| {
            let m = s.create_with(speech("en"), |m| {
                m.started_at = "2019-05-01T10:00:00+07:00".into();
                m.imported_at = Some(imported.into());
                m.status = MeetingStatus::Ready;
            });
            let video = s.dir(&m.unwrap().id).unwrap().join("video.mp4");
            fs::write(&video, "").unwrap();
            video
        };
        let (today, long_ago) = (import(&Local::now().to_rfc3339()), import("2020-01-01T10:00:00+07:00"));
        s.prune_videos().unwrap();
        assert!(today.exists() && !long_ago.exists());
    }

    #[test]
    fn prunes_only_old_videos_and_nothing_when_settings_are_unreadable() {
        let (t, s) = store("prune");
        assert_eq!(s.settings().video_retention_days, 14);
        let mut old = s.create(speech("vi")).unwrap();
        old.started_at = "2020-01-01T10:00:00+07:00".into();
        old.status = MeetingStatus::Ready;
        s.save(&old).unwrap();
        let new = s.create(speech("vi")).unwrap();
        let video = |id: &str| s.dir(id).unwrap().join("video.mp4");
        fs::write(video(&old.id), "").unwrap();
        fs::write(video(&new.id), "").unwrap();
        fs::write(t.0.join("settings.json"), "{").unwrap();
        assert!(s.prune_videos().is_err());
        assert!(video(&old.id).exists());
        fs::remove_file(t.0.join("settings.json")).unwrap();
        s.update_settings(|x| x.video_retention_days = 0).unwrap();
        s.prune_videos().unwrap();
        assert!(video(&old.id).exists());
        s.update_settings(|x| x.video_retention_days = 14).unwrap();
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
        let id = store.create(crate::languages::find("vi").unwrap()).unwrap().id;
        fs::write(store.dir(&id).unwrap().join("chat.json"), r#"[{"role":"assistant","text":"chào","at":""}]"#).unwrap();
        fs::write(root.join("settings.json"), r#"{"glossary":"x","videoRetentionDays":3}"#).unwrap();
        let chat = store.detail(&id, false).unwrap().chat;
        assert!(chat.len() == 1 && chat[0].steps.is_empty() && chat[0].files.is_empty() && chat[0].attachments.is_empty() && chat[0].run.is_none());
        let settings = store.settings();
        assert_eq!((settings.video_retention_days, settings.chat_model, settings.chat_mode), (3, ChatModel::Default, ChatMode::Edits));
        assert_eq!((settings.language, settings.meeting_language, settings.ask_language), (None, None, true));
        assert_eq!((settings.recap_model, settings.recap_effort), (ChatModel::Default, RecapEffort::Default));
        let later = r#"{"glossary":"x","recapModel":"nova","recapEffort":"high"}"#;
        fs::write(root.join("settings.json"), later).unwrap();
        let settings = store.read_settings().unwrap();
        assert_eq!((settings.glossary.as_str(), settings.recap_model, settings.recap_effort), ("x", ChatModel::Default, RecapEffort::High));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_meeting_from_before_there_were_languages_is_vietnamese() {
        let root = std::env::temp_dir().join(format!("recap-core-old-meeting-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let dir = store.dir("2026-12-29_21-33-05").unwrap();
        fs::create_dir_all(&dir).unwrap();
        let old = r#"{"id":"2026-12-29_21-33-05","title":"Cuộc họp 29/12, 21:33","startedAt":"2026-12-29T21:33:05+07:00","durationSec":3.0,"status":"ready","error":null,"hasVideo":false}"#;
        fs::write(dir.join("meeting.json"), old).unwrap();
        fs::write(dir.join("segments.jsonl"), "{\"start\":1.0,\"end\":2.0,\"speaker\":\"me\",\"text\":\"chào\"}\n").unwrap();
        let read = store.get("2026-12-29_21-33-05").unwrap();
        assert_eq!((read.language.as_str(), read.media_kind, read.imported_at), ("vi", MediaKind::Video, None));
        assert_eq!(read.measured, Measured::default());
        let measured = serde_json::to_value(store.detail("2026-12-29_21-33-05", false).unwrap().measurements).unwrap();
        let expected = serde_json::json!({ "transcriptSec": null, "recap": null, "speaking": { "me": 1.0, "others": 0.0 }, "disk": { "mediaBytes": 0, "shotsBytes": 0 } });
        assert_eq!(measured, expected);
        store.finalize_transcript("2026-12-29_21-33-05").unwrap();
        assert_eq!(fs::read_to_string(dir.join("transcript.md")).unwrap(), "[00:01] Tôi: chào\n");
        fs::remove_dir_all(root).unwrap();
    }
}
