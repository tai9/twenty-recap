//! Small rules of the shell that are worth testing on their own.
use recap_core::model::MeetingStatus;
use std::path::{Path, PathBuf};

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
    match source_dir.map(|d| d.join("resources/models")) {
        Some(source) if !bundled.join("vi.tzf").exists() && source.join("vi.tzf").exists() => source,
        _ => bundled,
    }
}

/// Status and error of a meeting after a recap run. `failure` is None when it succeeded, `stopped` means the user
/// pressed stop, `had_recap` that an earlier recap was there before the run.
pub fn recap_outcome(failure: Option<String>, stopped: bool, had_recap: bool) -> (MeetingStatus, Option<String>) {
    match failure {
        None => (MeetingStatus::Ready, None),
        // The previous recap is still in place.
        Some(_) if stopped && had_recap => (MeetingStatus::Ready, None),
        Some(_) if stopped => (MeetingStatus::RecapFailed, Some("Đã dừng theo yêu cầu".into())),
        Some(error) => (MeetingStatus::RecapFailed, Some(error)),
    }
}

/// What to keep of a chat turn: the answer to save and the error to show. `partial` is what was streamed.
pub fn chat_outcome(result: Result<String, String>, stopped: bool, partial: String) -> (Option<String>, Option<String>) {
    match result {
        Ok(answer) => (Some(answer), None),
        // Stopping is what the user asked for, not an error.
        Err(_) if stopped => (Some(partial).filter(|p| !p.trim().is_empty()), None),
        Err(error) => (None, Some(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        std::fs::write(source.join("resources/models/vi.tzf"), b"x").unwrap();
        assert_eq!(models_dir(&bundle, Some(&source)), source.join("resources/models"));
        assert_eq!(models_dir(&bundle, None), bundle.join("resources/models"));
        std::fs::create_dir_all(bundle.join("resources/models")).unwrap();
        std::fs::write(bundle.join("resources/models/vi.tzf"), b"x").unwrap();
        assert_eq!(models_dir(&bundle, Some(&source)), bundle.join("resources/models"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_stopped_recap_keeps_the_old_one_if_there_was_one() {
        use MeetingStatus::*;
        let failure = || Some("Đã dừng".to_string());
        assert_eq!(recap_outcome(failure(), true, true), (Ready, None));
        assert_eq!(recap_outcome(failure(), true, false), (RecapFailed, Some("Đã dừng theo yêu cầu".into())));
    }

    #[test]
    fn a_recap_that_finished_or_failed_is_reported_as_such() {
        use MeetingStatus::*;
        // Stop pressed after Claude had already finished changes nothing.
        assert_eq!(recap_outcome(None, true, false), (Ready, None));
        assert_eq!(recap_outcome(Some("Mất mạng".into()), false, true), (RecapFailed, Some("Mất mạng".into())));
    }

    #[test]
    fn a_stopped_answer_is_saved_as_far_as_it_got() {
        let stopped = || Err("Đã dừng".to_string());
        assert_eq!(chat_outcome(stopped(), true, "Còn hai".into()), (Some("Còn hai".into()), None));
        assert_eq!(chat_outcome(stopped(), true, " \n".into()), (None, None));
        assert_eq!(chat_outcome(Err("Mất mạng".into()), false, "Còn".into()), (None, Some("Mất mạng".into())));
        assert_eq!(chat_outcome(Ok("Đủ".into()), true, "Đ".into()), (Some("Đủ".into()), None));
    }
}
