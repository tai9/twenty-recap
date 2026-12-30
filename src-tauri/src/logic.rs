//! Small rules of the shell that are worth testing on their own.
use crate::applog::report;
use anyhow::Context;
use recap_claude::Wish;
use recap_core::languages::{BUNDLED, Language};
use recap_core::model::{ChatMode, ChatModel, ClaudeRun, Meeting, MeetingStatus, RecapEffort, RecapRun, Settings, Tokens};
use recap_core::store::Store;
use recap_lang::{Lang, tr};
use std::path::{Path, PathBuf};

/// The videos of recordings that were cut short, which may need repair.
pub fn cut_short_videos(store: &Store, recovered: &[Meeting]) -> Vec<PathBuf> {
    let video = |m: &Meeting| Some(store.dir(&m.id).ok()?.join("video.mp4")).filter(|v| v.is_file());
    recovered.iter().filter(|m| m.imported_at.is_none()).filter_map(video).collect()
}

/// Loudness of a chunk as 0..1 on a decibel scale (-60 dBFS and below is silence).
pub fn level(pcm: &[f32]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let rms = (pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32).sqrt();
    // log10(0) is -inf, which clamps to 0.
    ((20.0 * rms.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// True while the transcript or the recap is still being produced, so Claude must not be asked anything.
pub fn is_processing(status: MeetingStatus) -> bool {
    use MeetingStatus::*;
    matches!(status, Recording | Transcribing | Recapping)
}

/// The folder holding the speech models: the bundled one, else the source tree's (debug builds only).
pub fn models_dir(resource_dir: &Path, source_dir: Option<&Path>) -> PathBuf {
    let bundled = resource_dir.join("resources/models");
    let complete = |dir: &Path| BUNDLED.iter().all(|file| dir.join(file).exists());
    match source_dir.map(|d| d.join("resources/models")) {
        Some(source) if !complete(&bundled) && complete(&source) => source,
        _ => bundled,
    }
}

/// Status and error of a meeting after a recap run. `failure` is None when it succeeded, `stopped` means the user
/// pressed stop, `had_recap` that an earlier recap is there as it was before the run.
pub fn recap_outcome(failure: Option<String>, stopped: bool, had_recap: bool) -> (MeetingStatus, Option<String>) {
    match failure {
        None => (MeetingStatus::Ready, None),
        // The previous recap is still in place.
        Some(_) if stopped && had_recap => (MeetingStatus::Ready, None),
        Some(_) if stopped => (MeetingStatus::RecapFailed, Some(tr!("Stopped, as you asked", "Đã dừng theo yêu cầu").into())),
        Some(error) => (MeetingStatus::RecapFailed, Some(error)),
    }
}

/// The numbers to keep after a recap run: `new` when it succeeded, else those of the `old` recap as long as that is still
/// the one there.
pub fn recap_measured(old: Option<RecapRun>, new: Option<RecapRun>, rewritten: bool) -> Option<RecapRun> {
    new.or(old.filter(|_| !rewritten))
}

pub fn claude_run(seconds: f64, run: recap_claude::Run) -> ClaudeRun {
    let tokens = run.tokens.map(|t| Tokens { input: t.input, cache_read: t.cache_read, cache_write: t.cache_write, output: t.output });
    ClaudeRun { seconds, model: run.model, effort: run.effort, tokens }
}

/// The error to show for a chat turn and whether its message is worth keeping. `answered` is true when there is
/// any text, step or file to keep.
pub fn chat_outcome(failure: Option<String>, stopped: bool, answered: bool) -> (bool, Option<String>) {
    // Stopping is what the user asked for, not an error.
    (answered, if stopped { None } else { failure })
}

/// The permission mode of the CLI for the user's choice.
pub fn permission_mode(mode: ChatMode) -> &'static str {
    match mode {
        ChatMode::Ask => "manual",
        ChatMode::Edits => "acceptEdits",
        ChatMode::Auto => "auto",
    }
}

/// The model alias to ask for; None leaves the user's default.
pub fn model_alias(model: ChatModel) -> Option<&'static str> {
    match model {
        ChatModel::Default => None,
        ChatModel::Opus => Some("opus"),
        ChatModel::Sonnet => Some("sonnet"),
        ChatModel::Haiku => Some("haiku"),
    }
}

pub fn recap_wish(model: ChatModel, effort: RecapEffort) -> Wish {
    let effort = match effort {
        RecapEffort::Default => None,
        RecapEffort::Low => Some("low"),
        RecapEffort::Medium => Some("medium"),
        RecapEffort::High => Some("high"),
    };
    Wish { model: model_alias(model), effort }
}

/// The language of the UI: the user's choice, else the machine's.
pub fn ui_language(settings: &Settings) -> Lang {
    settings.language.unwrap_or_else(Lang::system)
}

/// What a recap of a meeting in `language` is asked for in: one of the app's two languages, or the English prompt and the
/// name of another.
pub fn recap_language(language: &Language) -> (Lang, Option<String>) {
    let other = (!["en", "vi"].contains(&language.code)).then(|| format!("{} ({})", language.name, language.native_name));
    (Lang::from_locale(language.code), other)
}

/// Carries the conversation on in Claude Desktop, else starts a new session there.
pub fn open_with_fallback(
    resume: impl FnOnce() -> anyhow::Result<()>,
    link: impl FnOnce() -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    if let Err(e) = resume() {
        report("open the session in Claude Desktop", e);
        link().context(tr!("Could not open Claude Desktop. Install Claude Desktop and try again.", "Không mở được Claude Desktop. Hãy cài Claude Desktop rồi thử lại."))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use recap_core::languages::{LANGUAGES, find};

    #[test]
    fn only_recovered_meetings_with_a_video_are_repaired() {
        let root = std::env::temp_dir().join(format!("recap-repair-{}", std::process::id()));
        let store = Store::open(&root).unwrap();
        let (with, without, untouched) = (store.create(&LANGUAGES[0]).unwrap(), store.create(&LANGUAGES[0]).unwrap(), store.create(&LANGUAGES[0]).unwrap());
        for meeting in [&with, &untouched] {
            std::fs::write(store.dir(&meeting.id).unwrap().join("video.mp4"), "x").unwrap();
        }
        let videos = cut_short_videos(&store, &[with.clone(), without]);
        assert_eq!(videos, [store.dir(&with.id).unwrap().join("video.mp4")]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_recap_is_in_the_meetings_language() {
        let of = |code| recap_language(find(code).unwrap());
        assert_eq!((of("en"), of("vi")), ((Lang::En, None), (Lang::Vi, None)));
        assert_eq!(of("fr"), (Lang::En, Some("French (Français)".into())));
        assert_eq!(of("zh-Hant").1.unwrap(), "Chinese (Traditional) (繁體中文)");
    }

    #[test]
    fn level_of_silence_and_nothing_is_zero() {
        assert_eq!(level(&[]), 0.0);
        assert_eq!(level(&[0.0; 160]), 0.0);
        assert_eq!(level(&[0.0005; 160]), 0.0);
    }

    #[test]
    fn level_is_logarithmic_and_capped() {
        assert!((level(&[0.031_622_78; 160]) - 0.5).abs() < 0.01); // -30 dBFS
        assert!((level(&[1.0; 160]) - 1.0).abs() < 1e-6);
        assert_eq!(level(&[4.0; 160]), 1.0);
    }

    #[test]
    fn only_unfinished_meetings_are_processing() {
        use MeetingStatus::*;
        assert!(is_processing(Recording) && is_processing(Transcribing) && is_processing(Recapping));
        assert!(!is_processing(Ready) && !is_processing(RecapFailed));
    }

    #[test]
    fn models_come_from_the_bundle_first_then_the_source_tree() {
        let root = std::env::temp_dir().join(format!("recap-models-{}", std::process::id()));
        let (bundle, source) = (root.join("bundle"), root.join("source"));
        std::fs::create_dir_all(source.join("resources/models")).unwrap();
        BUNDLED.iter().for_each(|f| std::fs::write(source.join("resources/models").join(f), b"x").unwrap());
        assert_eq!(models_dir(&bundle, Some(&source)), source.join("resources/models"));
        assert_eq!(models_dir(&bundle, None), bundle.join("resources/models"));
        std::fs::create_dir_all(bundle.join("resources/models")).unwrap();
        // One language alone is what an older build left behind.
        std::fs::write(bundle.join("resources/models/vi.tzf"), b"x").unwrap();
        assert_eq!(models_dir(&bundle, Some(&source)), source.join("resources/models"));
        BUNDLED.iter().for_each(|f| std::fs::write(bundle.join("resources/models").join(f), b"x").unwrap());
        assert_eq!(models_dir(&bundle, Some(&source)), bundle.join("resources/models"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn numbers_stay_with_the_recap_they_are_about() {
        let run = |seconds| RecapRun { run: claude_run(seconds, Default::default()), screenshots: 0, note: None };
        let (old, new) = (Some(run(10.0)), Some(run(20.0)));
        assert_eq!(recap_measured(old.clone(), new.clone(), true), new);
        // Stopped or failed: the old recap is back in its place, or it is not.
        assert_eq!(recap_measured(old.clone(), None, false), old);
        assert_eq!(recap_measured(old, None, true), None);
        assert_eq!(recap_measured(None, None, false), None);
    }

    #[test]
    fn a_stopped_recap_keeps_the_old_one_if_there_was_one() {
        use MeetingStatus::*;
        let failure = || Some("Đã dừng".to_string());
        assert_eq!(recap_outcome(failure(), true, true), (Ready, None));
        assert_eq!(recap_outcome(failure(), true, false), (RecapFailed, Some("Stopped, as you asked".into())));
    }

    #[test]
    fn a_recap_that_finished_or_failed_is_reported_as_such() {
        use MeetingStatus::*;
        // Stop pressed after Claude had already finished changes nothing.
        assert_eq!(recap_outcome(None, true, false), (Ready, None));
        assert_eq!(recap_outcome(Some("Mất mạng".into()), false, true), (RecapFailed, Some("Mất mạng".into())));
    }

    #[test]
    fn a_stopped_or_failed_turn_keeps_what_it_got_done() {
        assert_eq!(chat_outcome(None, false, true), (true, None));
        // Stopping is what the user asked for, not an error.
        assert_eq!(chat_outcome(Some("Đã dừng".into()), true, true), (true, None));
        assert_eq!(chat_outcome(Some("Đã dừng".into()), true, false), (false, None));
        assert_eq!(chat_outcome(Some("Mất mạng".into()), false, true), (true, Some("Mất mạng".into())));
        assert_eq!(chat_outcome(Some("Mất mạng".into()), false, false), (false, Some("Mất mạng".into())));
    }

    #[test]
    fn chat_choices_map_to_the_cli() {
        assert_eq!([ChatMode::Ask, ChatMode::Edits, ChatMode::Auto].map(permission_mode), ["manual", "acceptEdits", "auto"]);
        assert_eq!([ChatModel::Default, ChatModel::Opus, ChatModel::Sonnet, ChatModel::Haiku].map(model_alias),
            [None, Some("opus"), Some("sonnet"), Some("haiku")]);
    }

    #[test]
    fn desktop_falls_back_to_a_new_session_and_says_when_it_is_missing() {
        let mut linked = false;
        open_with_fallback(|| Ok(()), || { linked = true; Ok(()) }).unwrap();
        assert!(!linked);
        open_with_fallback(|| anyhow::bail!("no session"), || { linked = true; Ok(()) }).unwrap();
        assert!(linked);
        let error = open_with_fallback(|| anyhow::bail!("x"), || anyhow::bail!("open exited 1")).unwrap_err();
        assert!(format!("{error:#}").contains("Install Claude Desktop"), "{error:#}");
    }

    #[test]
    fn the_users_language_wins_over_the_machines() {
        let settings = |language| Settings { language, ..Default::default() };
        assert_eq!(ui_language(&settings(Some(Lang::Vi))), Lang::Vi);
        assert_eq!(ui_language(&settings(Some(Lang::En))), Lang::En);
        assert_eq!(ui_language(&settings(None)), Lang::system());
    }
}
