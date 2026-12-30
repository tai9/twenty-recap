//! Live transcription of the two audio tracks with tinyasr's full-context pass.
use crate::echo::letters_per_word;
use crate::languages::{Language, ModelFolders};
use crate::model::{Segment, Speaker};
use anyhow::{Result, anyhow};
use recap_lang::{tr, trf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use tinyasr::{DEFAULT_BEAM, Models, Transcription, Word};

/// Two recognizer threads (mic = Me, system audio = Others) fed while recording.
pub struct Transcriber {
    me: Track,
    others: Track,
}

struct Track {
    audio: Sender<Vec<f32>>,
    worker: JoinHandle<()>,
}

type OnSegment = Arc<dyn Fn(Segment) + Send + Sync>;

impl Transcriber {
    /// Loads the model of `language`, which has to be on this computer. `on_segment` is called from a worker thread with each finished
    /// sentence. `glossary` holds terms, one per line or comma separated.
    pub fn start(
        folders: &ModelFolders,
        language: &Language,
        glossary: &str,
        on_segment: impl Fn(Segment) + Send + Sync + 'static,
    ) -> Result<Self> {
        let (file, code) = (folders.require(language)?, language.model_code);
        let failed = |e: String| {
            anyhow!(trf!("Could not load the speech model {}: {e}", "Không tải được mô hình nhận dạng giọng nói {}: {e}", file.display()))
        };
        let models = Models::load_file(&file, folders.vad())
            .map_err(|e| failed(e.to_string()))?;
        // Fail here, not in a worker, if this model cannot recognize the language.
        Transcription::new(&models, code, DEFAULT_BEAM).map_err(failed)?;
        let models = Arc::new(models);
        let terms = Arc::new(terms(glossary));
        let on_segment: OnSegment = Arc::new(on_segment);
        let track = |speaker| -> Result<Track> {
            let (audio, rx) = channel();
            let (models, terms, on_segment) = (models.clone(), terms.clone(), on_segment.clone());
            let worker = std::thread::Builder::new()
                .name(format!("asr-{speaker:?}"))
                .spawn(move || recognize(&models, code, &terms, speaker, rx, &*on_segment))?;
            Ok(Track { audio, worker })
        };
        Ok(Transcriber { me: track(Speaker::Me)?, others: track(Speaker::Others)? })
    }

    /// 16 kHz mono samples, continuous from the start of the recording. Never blocks.
    pub fn push(&self, speaker: Speaker, pcm: &[f32]) {
        let track = match speaker {
            Speaker::Me => &self.me,
            Speaker::Others => &self.others,
        };
        // Fails only if the worker died; `finish` reports that.
        let _ = track.audio.send(pcm.to_vec());
    }

    /// Decodes what is left; returns when both tracks are done and all segments were reported.
    pub fn finish(self) -> Result<()> {
        // Closing both channels first lets the two tracks finish at the same time.
        let workers = [self.me, self.others].map(|t| t.worker);
        let results = workers.map(JoinHandle::join);
        if results.iter().any(|r| r.is_err()) {
            return Err(anyhow!(tr!("Speech recognition failed partway. The end of the transcript may be missing.", "Nhận dạng giọng nói bị lỗi giữa chừng; transcript có thể thiếu đoạn cuối.")));
        }
        Ok(())
    }
}

fn recognize(models: &Models, code: &str, terms: &[String], speaker: Speaker, audio: Receiver<Vec<f32>>, on_segment: &dyn Fn(Segment)) {
    let Ok(mut t) = Transcription::new(models, code, DEFAULT_BEAM) else { return };
    let phrases: Vec<&str> = terms.iter().map(String::as_str).collect();
    t.set_context_phrases(&phrases, 0.0); // 0: the library's default score
    let report = |t: &mut Transcription| {
        while let Some(words) = t.next() {
            if let Some(s) = segment(speaker, &words) {
                on_segment(s);
            }
        }
    };
    while let Ok(pcm) = audio.recv() {
        t.push(&pcm);
        // Catch up on what queued while decoding before looking for the next sentence.
        audio.try_iter().for_each(|more| t.push(&more));
        report(&mut t);
    }
    t.finish();
    report(&mut t);
}

fn terms(glossary: &str) -> Vec<String> {
    glossary.split([',', ';', '\n']).map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect()
}

/// One decoded piece (a sentence) as a segment.
fn segment(speaker: Speaker, words: &[Word]) -> Option<Segment> {
    let (first, last) = (words.first()?, words.last()?);
    let mut text = String::new();
    for w in words {
        if !text.is_empty() && !w.join {
            text.push(' ');
        }
        text.push_str(&w.text);
    }
    // Some models end every piece with a Latin full stop, also in Chinese and Japanese and after their own.
    if let Some(body) = text.strip_suffix('.')
        && let Some(last) = body.chars().last()
        && (letters_per_word(last) == 2 || ['。', '？', '！'].contains(&last))
    {
        text = body.to_string();
        if letters_per_word(last) == 2 {
            text.push('。');
        }
    }
    Some(Segment { start: first.start.into(), end: last.end.into(), speaker, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_words_into_a_sentence_and_splits_the_glossary() {
        let word = |text: &str, start: f32, join| Word { text: text.into(), start, end: start + 0.5, join };
        let s = segment(Speaker::Me, &[word("Deploy", 1.0, false), word("lên", 1.5, false), word(".", 2.0, true)]).unwrap();
        assert_eq!((s.text.as_str(), s.start, s.end), ("Deploy lên.", 1.0, 2.5));
        assert_eq!(segment(Speaker::Me, &[]), None);
        for (heard, text) in [("送ります。.", "送ります。"), ("送ります.", "送ります。"), ("行吗？", "行吗？"), ("v2.", "v2."), ("ศุกร์.", "ศุกร์.")] {
            assert_eq!(segment(Speaker::Me, &[word(heard, 0.0, false)]).unwrap().text, text);
        }
        assert_eq!(terms("Tauri, Supabase\n\n Twenty Recap ;"), ["Tauri", "Supabase", "Twenty Recap"]);
    }
}
