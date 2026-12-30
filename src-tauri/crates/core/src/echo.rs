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
    let keep: Vec<bool> = segments.iter().map(|s| s.speaker != Speaker::Me || !is_echo(s, &others)).collect();
    let mut keep = keep.into_iter();
    segments.retain(|_| keep.next().unwrap_or(true));
    segments
}

fn is_echo(me: &Segment, others: &[(&Segment, Vec<String>)]) -> bool {
    let mine = words(&me.text);
    // Too short to judge by a share: "ok", "sounds good" or "dạ vâng" is often a real answer.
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

/// Lowercase words without punctuation. A script without spaces between its words gives every `letters_per_word` letters in
/// a row instead, each one letter on from the last.
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut run: Vec<char> = Vec::new();
    for c in text.chars() {
        let spaceless = letters_per_word(c) > 0;
        if (spaceless || c.is_whitespace()) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if !c.is_alphanumeric() {
            // Where the spaces and marks go in such a script is a matter of taste.
            continue;
        }
        if !run.first().is_none_or(|&r| letters_per_word(r) == letters_per_word(c)) {
            split_run(&mut run, &mut words);
        }
        if spaceless { run.push(c) } else { word.extend(c.to_lowercase()) }
    }
    split_run(&mut run, &mut words);
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn split_run(run: &mut Vec<char>, words: &mut Vec<String>) {
    if let Some(&first) = run.first() {
        let n = letters_per_word(first).min(run.len());
        words.extend(run.windows(n).map(|w| w.iter().collect::<String>()));
        run.clear();
    }
}

/// About how many letters make a word, in a script that puts no spaces between words. 0: a script that does.
pub(crate) fn letters_per_word(c: char) -> usize {
    match c {
        // Chinese characters and kana.
        '\u{3005}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}' => 2,
        // Thai, Lao, Burmese, Khmer.
        '\u{0E00}'..='\u{0EFF}' | '\u{1000}'..='\u{109F}' | '\u{1780}'..='\u{17FF}' => 3,
        _ => 0,
    }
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
    use crate::model::Speaker::{Me, Others, Unknown};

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
    fn english_works_the_same_way() {
        let v = vec![
            seg(Others, 10.0, 13.0, "We don't ship the new build until Friday."),
            seg(Me, 10.3, 13.2, "we don't ship the new bill until Friday"),
            seg(Me, 13.5, 15.0, "I'll tell the customer today."),
            seg(Others, 15.2, 16.0, "Sounds good."),
            seg(Me, 17.0, 17.6, "Sounds good."),
        ];
        assert_eq!(texts(v), ["We don't ship the new build until Friday.", "I'll tell the customer today.", "Sounds good.", "Sounds good."]);
    }

    #[test]
    fn scripts_without_spaces_are_compared_a_few_letters_at_a_time() {
        assert_eq!(words("我们用 Supabase，好。"), ["我们", "们用", "supabase", "好"]);
        assert_eq!(words("ได้ครับ"), ["ไดค", "ดคร", "ครั", "รับ"]);
        assert_eq!(words("Don't stop"), ["dont", "stop"]);
        // Said by others; my microphone's version of it; something of my own at the same time.
        let cases = [
            ("今天下午我们会在发布之前检查付款流程。", "今天下午我们会在发布前检查付款流程", "我还没有看完客户的报告。"),
            ("今日の午後、リリースの前に支払いを確認します。", "今日の午後リリース前に支払いを確認します", "私はまだ報告書を読んでいません。"),
            ("บ่ายนี้เราจะตรวจสอบการชำระเงินก่อนเปิดตัว", "บ่ายนี้เราจะตรวจสอบ การชำระเงินก่อนเปิดตัว", "ผมยังอ่านรายงานของลูกค้าไม่จบครับ"),
        ];
        for (theirs, echo, mine) in cases {
            let v = vec![seg(Others, 10.0, 14.0, theirs), seg(Me, 10.3, 14.2, echo), seg(Me, 10.5, 14.0, mine)];
            assert_eq!(texts(v), [theirs, mine]);
        }
    }

    #[test]
    fn right_to_left_and_accented_scripts_work_like_english() {
        for (theirs, echo, mine) in [
            ("سنراجع نظام الدفع قبل الإصدار، بعد الظهر.", "سنراجع نظام الدفع قبل الإصدار بعد الظهر", "لم أقرأ تقرير العميل حتى الآن."),
            ("हम आज दोपहर भुगतान की जाँच करेंगे।", "हम आज दोपहर भुगतान की जांच करेंगे", "मैंने ग्राहक की रिपोर्ट नहीं पढ़ी है।"),
            ("오늘 오후에 출시 전에 결제를 확인하겠습니다.", "오늘 오후에 출시 전에 결제를 확인하겠습니다", "저는 고객 보고서를 아직 못 읽었어요."),
        ] {
            let v = vec![seg(Others, 10.0, 14.0, theirs), seg(Me, 10.3, 14.2, echo), seg(Me, 10.5, 14.0, mine)];
            assert_eq!(texts(v), [theirs, mine]);
        }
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
    fn a_file_with_one_track_has_no_echo() {
        let v = vec![seg(Unknown, 0.0, 2.0, "We ship on Friday."), seg(Unknown, 1.0, 3.0, "We ship on Friday."), seg(Unknown, 3.0, 4.0, "Ok.")];
        assert_eq!(texts(v).len(), 3);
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
