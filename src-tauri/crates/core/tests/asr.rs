//! End to end: two synthetic tracks pushed in small chunks, as the capture does.
use recap_core::asr::Transcriber;
use recap_core::download::{SOURCE, fetch};
#[cfg(unix)]
use recap_core::model::{Segment, Speaker};
use recap_core::languages::{LANGUAGES, MODELS, ModelFolders, VAD, find};
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;
use std::sync::atomic::AtomicBool;
#[cfg(unix)]
use std::sync::{Arc, Mutex};
#[cfg(unix)]
use std::time::Instant;

#[cfg(unix)]
const RATE: usize = 16_000;

#[cfg(unix)]
fn speak(dir: &Path, voice: &str, name: &str, text: &str) -> Vec<f32> {
    let (aiff, raw) = (dir.join(format!("{name}.aiff")), dir.join(format!("{name}.f32")));
    let ok = |c: &mut Command| assert!(c.status().unwrap().success(), "{c:?}");
    ok(Command::new("say").args(["-v", voice, "-o"]).arg(&aiff).arg(text));
    ok(Command::new("ffmpeg").args(["-v", "error", "-y", "-i"]).arg(&aiff).args(["-f", "f32le", "-ar", "16000", "-ac", "1"]).arg(&raw));
    std::fs::read(raw).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
}

/// What is said on each track, and what must be found in its transcript.
#[cfg(unix)]
struct Talk<'a> {
    language: &'a str,
    voice: &'a str,
    glossary: &'a str,
    others: (&'a str, &'a [&'a str]),
    me: (&'a str, &'a [&'a str]),
}

#[cfg(unix)]
#[test]
fn transcribes_two_vietnamese_tracks_live() {
    transcribes_live(&Talk {
        language: "vi",
        voice: "Linh",
        glossary: "thanh toán, khách hàng",
        others: ("Chiều nay chúng ta sẽ kiểm tra phần thanh toán trước khi phát hành.", &["thanh toán"]),
        me: ("Vâng, tôi sẽ gửi báo cáo cho khách hàng vào sáng thứ sáu.", &["khách hàng"]),
    });
}

#[cfg(unix)]
#[test]
fn transcribes_two_english_tracks_live() {
    transcribes_live(&Talk {
        language: "en",
        voice: "Samantha",
        glossary: "PostHog, customer",
        // Without the glossary this comes out as "Post Hog".
        others: ("This afternoon we will check the sign ups in PostHog before the release.", &["release", "posthog"]),
        me: ("Yes, I will send the report to the customer on Friday morning.", &["report", "customer", "friday"]),
    });
}

#[cfg(unix)]
fn transcribes_live(talk: &Talk) {
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/models");
    let folders = ModelFolders { bundled, downloaded: "/nonexistent".into() };
    let language = find(talk.language).unwrap();
    if folders.path(language).is_none() || !folders.vad().exists() {
        eprintln!("skipped: not every model is in {}", folders.bundled.display());
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("asr-{}-{}", talk.language, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let others = speak(&dir, talk.voice, "others", talk.others.0);
    let me = speak(&dir, talk.voice, "me", talk.me.0);
    std::fs::remove_dir_all(&dir).unwrap();

    // Others speak from 1 s; I answer 2 s after they are done. Both tracks have the same length.
    let me_at = RATE + others.len() + 2 * RATE;
    // 5 s of trailing silence: a sentence is closed after at most 3 s of it, plus 1 s of lookahead.
    let total = me_at + me.len() + 5 * RATE;
    let track = |speech: &[f32], at: usize| {
        let mut t = vec![0.0f32; total];
        t[at..at + speech.len()].copy_from_slice(speech);
        t
    };
    let (mic, system) = (track(&me, me_at), track(&others, RATE));

    let got = Arc::new(Mutex::new(Vec::<Segment>::new()));
    let sink = got.clone();
    let load = Instant::now();
    let t = Transcriber::start(&folders, language, talk.glossary, move |s| sink.lock().unwrap().push(s)).unwrap();
    let load = load.elapsed();
    let run = Instant::now();
    for (a, b) in mic.chunks(1600).zip(system.chunks(1600)) {
        t.push(Speaker::Me, a);
        t.push(Speaker::Others, b);
    }
    let pushed = run.elapsed();
    // Sentences arrive while still recording, not only at the end.
    while got.lock().unwrap().len() < 2 {
        assert!(run.elapsed().as_secs() < 60, "reported before finish: {:?}", got.lock().unwrap());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let live = run.elapsed();
    let stop = Instant::now();
    t.finish().unwrap();
    let stopped = stop.elapsed();

    let mut segs = got.lock().unwrap().clone();
    segs.sort_by(|a, b| a.start.total_cmp(&b.start));
    for s in &segs {
        println!("[{:6.2} - {:6.2}] {:?}: {}", s.start, s.end, s.speaker, s.text);
    }
    println!("audio {:.1} s x2, load {load:?}, push {pushed:?}, both sentences after {live:?}, finish {stopped:?}", total as f64 / RATE as f64);

    let of = |who| segs.iter().filter(|s| s.speaker == who).collect::<Vec<_>>();
    let text = |v: &[&Segment]| v.iter().map(|s| s.text.to_lowercase()).collect::<Vec<_>>().join(" ");
    let (o, m) = (of(Speaker::Others), of(Speaker::Me));
    for (heard, words) in [(&o, talk.others.1), (&m, talk.me.1)] {
        assert!(words.iter().all(|w| text(heard).contains(w)), "{words:?} in {heard:?}");
    }
    let secs = |n: usize| n as f64 / RATE as f64;
    for (v, at, len) in [(&o, RATE, others.len()), (&m, me_at, me.len())] {
        assert!(v.iter().all(|s| s.start >= secs(at) - 0.5 && s.end <= secs(at + len) + 0.5 && s.end > s.start), "{v:?}");
    }
}

#[test]
fn a_missing_model_is_explained() {
    let folders = ModelFolders { bundled: "/nonexistent".into(), downloaded: "/nonexistent".into() };
    let error = |code| Transcriber::start(&folders, find(code).unwrap(), "", |_| {}).err().unwrap().to_string();
    assert!(error("en").contains("Install the app again") && error("vi").contains("Install the app again"));
    assert_eq!(error("ja"), "日本語 has not been downloaded yet.");
}

/// Downloads every model (1.3 GB) the way the app does, and loads each with every code of the table:
/// `RECAP_MODELS=<folder> cargo test -p recap-core --test asr -- --ignored --nocapture`. What is in the folder is kept.
#[test]
#[ignore = "downloads 1.3 GB"]
fn every_model_downloads_and_knows_its_languages() {
    let folders = all_models();
    for language in LANGUAGES {
        Transcriber::start(&folders, language, "PostHog", |_| {}).unwrap_or_else(|e| panic!("{}: {e}", language.code)).finish().unwrap();
    }
    println!("{} languages in {} files", LANGUAGES.len(), MODELS.len());
}

/// All models in the folder named by RECAP_MODELS.
fn all_models() -> ModelFolders {
    let folder = PathBuf::from(std::env::var_os("RECAP_MODELS").expect("RECAP_MODELS names a folder"));
    for model in MODELS.iter().filter(|m| !folder.join(m.file).exists()) {
        fetch(SOURCE, model, &folder, &AtomicBool::new(false), &mut |_| {}).unwrap_or_else(|e| panic!("{}: {e}", model.file));
        println!("downloaded {}", model.file);
    }
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/models").join(VAD), folder.join(VAD)).unwrap();
    ModelFolders { bundled: folder.clone(), downloaded: folder }
}

/// Prints what is heard next to what was said, for every language macOS has a voice for. Judged by eye.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs every model"]
fn hears_the_voices_of_macos() {
    // Said in each: "This afternoon we will check the payment before the release. I will send the report to the customer on Friday."
    const SAID: &[(&str, &str, &str)] = &[
        ("es", "Mónica", "Esta tarde revisaremos el pago antes del lanzamiento. Enviaré el informe al cliente el viernes."),
        ("it", "Alice", "Questo pomeriggio controlleremo il pagamento prima del rilascio. Invierò il rapporto al cliente venerdì."),
        ("pt", "Luciana", "Hoje à tarde vamos verificar o pagamento antes do lançamento. Vou enviar o relatório ao cliente na sexta-feira."),
        ("fr", "Thomas", "Cet après-midi, nous allons vérifier le paiement avant la sortie. J'enverrai le rapport au client vendredi."),
        ("de", "Anna", "Heute Nachmittag prüfen wir die Zahlung vor der Veröffentlichung. Ich schicke dem Kunden den Bericht am Freitag."),
        ("ja", "Kyoko", "今日の午後、リリースの前に支払いを確認します。金曜日にお客様に報告書を送ります。"),
        ("zh-Hans", "Tingting", "今天下午我们会在发布之前检查付款流程。我星期五把报告发给客户。"),
        ("zh-Hant", "Meijia", "今天下午我們會在發布之前檢查付款流程。我星期五把報告發給客戶。"),
        ("yue", "Sinji", "今日下晝我哋會喺發佈之前檢查付款流程。我星期五會將報告send畀客戶。"),
        ("ko", "Yuna", "오늘 오후에 출시 전에 결제를 확인하겠습니다. 금요일에 고객에게 보고서를 보내겠습니다."),
        ("th", "Kanya", "บ่ายนี้เราจะตรวจสอบการชำระเงินก่อนเปิดตัว ฉันจะส่งรายงานให้ลูกค้าในวันศุกร์"),
        ("ar", "Majed", "سنراجع نظام الدفع بعد ظهر اليوم قبل الإصدار. سأرسل التقرير إلى العميل يوم الجمعة."),
        ("he", "Carmit", "היום אחר הצהריים נבדוק את התשלום לפני ההשקה. אשלח את הדוח ללקוח ביום שישי."),
        ("hi", "Lekha", "आज दोपहर हम रिलीज़ से पहले भुगतान की जाँच करेंगे। मैं शुक्रवार को ग्राहक को रिपोर्ट भेजूँगा।"),
        ("id", "Damayanti", "Sore ini kita akan memeriksa pembayaran sebelum peluncuran. Saya akan mengirim laporan ke pelanggan pada hari Jumat."),
        ("ru", "Milena", "Сегодня днём мы проверим оплату перед выпуском. Я отправлю отчёт клиенту в пятницу."),
        ("uk", "Lesya", "Сьогодні вдень ми перевіримо оплату перед випуском. Я надішлю звіт клієнту в п'ятницю."),
        ("tr", "Yelda", "Bu öğleden sonra yayından önce ödemeyi kontrol edeceğiz. Raporu müşteriye cuma günü göndereceğim."),
        ("pl", "Zosia", "Dziś po południu sprawdzimy płatność przed wydaniem. Wyślę raport klientowi w piątek."),
        ("nl", "Xander", "Vanmiddag controleren we de betaling voor de release. Ik stuur het rapport vrijdag naar de klant."),
        ("el", "Melina", "Σήμερα το απόγευμα θα ελέγξουμε την πληρωμή πριν από την κυκλοφορία. Θα στείλω την αναφορά στον πελάτη την Παρασκευή."),
    ];
    let folders = all_models();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("voices-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for &(code, voice, said) in SAID {
        let mut audio = vec![0.0; RATE];
        audio.extend(speak(&dir, voice, code, said));
        audio.resize(audio.len() + 5 * RATE, 0.0);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let sink = heard.clone();
        let t = Transcriber::start(&folders, find(code).unwrap(), "", move |s| sink.lock().unwrap().push(s.text)).unwrap();
        audio.chunks(1600).for_each(|chunk| t.push(Speaker::Others, chunk));
        t.finish().unwrap();
        let heard = heard.lock().unwrap().join(" | ");
        println!("{code}\n  said  {said}\n  heard {heard}");
        assert!(!heard.is_empty(), "{code}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
