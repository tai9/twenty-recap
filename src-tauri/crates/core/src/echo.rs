//! Without headphones the mic also hears the speakers: drops "Me" segments that only repeat "Others".
use crate::model::{Segment, Speaker};

/// How far apart (s) a word and its echo may be.
const SLACK: f64 = 1.5;
/// Share of a "Me" sentence's words that must be found, in order, among what "Others" said.
const MATCH: f64 = 0.6;

/// Returns the segments sorted by start, without the echoes.
pub fn remove_echo(mut segments: Vec<Segment>) -> Vec<Segment> {
    segments.sort_by(|a, b| a.start.total_cmp(&b.start));
    let others: Vec<(&Segment, Vec<String>)> =
        segments.iter().filter(|s| s.speaker == Speaker::Others).map(|s| (s, words(&s.text))).collect();
    let keep: Vec<bool> = segments.iter().map(|s| s.speaker == Speaker::Others || !is_echo(s, &others)).collect();
    let mut keep = keep.into_iter();
    segments.retain(|_| keep.next().unwrap_or(true));
    segments
}

fn is_echo(me: &Segment, others: &[(&Segment, Vec<String>)]) -> bool {
    let mine = words(&me.text);
    // Too short to judge by a share: "ok" or "dạ vâng" is often a real answer.
    if mine.len() <= 2 {
        return !mine.is_empty() && others.iter().any(|(o, w)| o.start < me.end && me.start < o.end && *w == mine);
    }
    // Only the words said around the same time; word times are spread evenly over their sentence.
    let (from, to) = (me.start - SLACK, me.end + SLACK);
    let theirs: Vec<&String> = others
        .iter()
        .flat_map(|(o, w)| {
            let step = (o.end - o.start) / w.len().max(1) as f64;
            w.iter().enumerate().filter_map(move |(i, word)| {
                let start = o.start + i as f64 * step;
                (start <= to && start + step >= from).then_some(word)
            })
        })
        .collect();
    lcs(&mine, &theirs) as f64 >= MATCH * mine.len() as f64
}

/// Lowercase words without punctuation.
fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Length of the longest common subsequence.
fn lcs(a: &[String], b: &[&String]) -> usize {
    let mut row = vec![0; b.len() + 1];
    for x in a {
        let mut diagonal = 0;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == *y { diagonal + 1 } else { above.max(row[j]) };
            diagonal = above;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Speaker::{Me, Others};

    fn seg(speaker: crate::model::Speaker, start: f64, end: f64, text: &str) -> Segment {
        Segment { start, end, speaker, text: text.into() }
    }
    fn texts(v: Vec<Segment>) -> Vec<String> {
        remove_echo(v).into_iter().map(|s| s.text).collect()
    }

    #[test]
    fn drops_repeat_of_others_despite_case_punctuation_and_misheard_words() {
        let v = vec![
            seg(Me, 10.4, 13.4, "chiều nay mình deploy bản mới lên sờ"),
            seg(Others, 10.0, 13.0, "Chiều nay, mình deploy bản mới lên server."),
        ];
        assert_eq!(texts(v), ["Chiều nay, mình deploy bản mới lên server."]);
    }

    #[test]
    fn keeps_own_speech_and_repeats_outside_the_window_sorted_by_start() {
        let v = vec![
            seg(Me, 30.0, 33.0, "chiều nay mình deploy bản mới"),
            seg(Me, 11.0, 13.0, "tôi chưa kiểm tra xong phần thanh toán"),
            seg(Others, 10.0, 13.0, "chiều nay mình deploy bản mới"),
        ];
        assert_eq!(texts(v), ["chiều nay mình deploy bản mới", "tôi chưa kiểm tra xong phần thanh toán", "chiều nay mình deploy bản mới"]);
    }

    #[test]
    fn matches_across_several_others_segments() {
        let v = vec![
            seg(Others, 0.0, 2.0, "Mình chốt thiết kế."),
            seg(Others, 2.2, 4.0, "Rồi gửi khách hàng."),
            seg(Me, 0.2, 4.1, "mình chốt thiết kế rồi gửi khách hàng"),
        ];
        assert_eq!(texts(v).len(), 2);
    }

    #[test]
    fn does_not_match_words_scattered_over_a_long_sentence_far_away() {
        let long = "mình sẽ làm phần này trước rồi tính tiếp nhé còn lại để tuần sau bàn thêm với khách hàng và đội thiết kế về giao diện mới";
        let v = vec![seg(Others, 0.0, 20.0, long), seg(Me, 18.0, 19.5, "mình sẽ làm phần này")];
        assert_eq!(texts(v).len(), 2);
    }

    #[test]
    fn short_replies_need_a_full_match_and_overlap() {
        let v = vec![
            seg(Others, 0.0, 1.0, "Dạ vâng."),
            seg(Me, 0.3, 1.2, "dạ vâng"),
            seg(Me, 1.8, 2.4, "Dạ vâng"),
            seg(Others, 5.0, 8.0, "ok mình bắt đầu họp nhé"),
            seg(Me, 5.0, 5.5, "Ok."),
        ];
        assert_eq!(texts(v), ["Dạ vâng.", "Dạ vâng", "ok mình bắt đầu họp nhé", "Ok."]);
    }
}
