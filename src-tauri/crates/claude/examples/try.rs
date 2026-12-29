//! One real run against the installed CLI (uses the plan's quota): a recap, a question and an edit.
//! `cargo run -p recap-claude --example try [meeting-dir]`; without a folder a sample one is made and removed.
use recap_claude::{Cancel, ClaudeState, Control, Event, Turn, chat, recap, state};
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

const SAMPLE: &str = "[00:03] Tôi: Ok mọi người, hôm nay mình chốt kế hoạch cho bản beta của app đặt lịch nha.
[00:11] Người khác: Dạ, em update trước. Phần login em làm xong rồi, xài Suta 3C auth, đăng nhập bằng gô gồ được.
[00:24] Tôi: Còn đăng nhập bằng Apple thì sao?
[00:28] Người khác: Cái đó chưa, em cần tài khoản đe vơ lốp pơ, chắc thứ tư em làm.
[00:41] Tôi: Ok. Apple bắt buộc nếu có Google nên không bỏ được đâu.
[00:52] Người khác: Dạ. Với lại em đang chờ chị Hạnh mơ thu request phần database, chưa merge thì em không test được.
[01:05] Người khác: Chị review tối nay, sáng mai chị mơ.
[01:20] Tôi: Tiếp theo là phần thanh toán. Mình tính làm trong beta hay để sau?
[01:31] Người khác: Theo chị nên để sau, beta chỉ cần đặt lịch với nhắc lịch thôi.
[01:44] Người khác: Em cũng nghĩ vậy, tích hợp stripe mất ít nhất một tuần, rồi còn phải test hoàn tiền.
[02:02] Tôi: Vậy chốt nha, thanh toán không nằm trong beta, mình xem lại sau khi có 20 người dùng thử.
[02:19] Tôi: Giờ tới nhắc lịch. Dùng pút nô ti phi cây sần hay SMS?
[02:30] Người khác: SMS tốn tiền, em đề xuất push thôi, dùng Firebase.
[02:41] Người khác: Nhưng khách lớn tuổi hay tắt thông báo lắm, chị lo tỉ lệ khách quên lịch.
[02:55] Tôi: Thì beta cứ push trước, đo tỉ lệ no show, cao quá thì tính SMS.
[03:12] Người khác: Đo bằng gì ạ? Post hog được không?
[03:18] Tôi: Được, gắn Post hog, Khoa lo phần đó luôn.
[03:25] Người khác: Dạ em nhận, em gắn trước thứ sáu.
[03:40] Tôi: Deadline beta là ngày mười lăm tháng một, kịp không?
[03:48] Người khác: Kịp nếu design màn đặt lịch xong trong tuần này.
[04:01] Người khác: Design chị còn thiếu màn trống với màn lỗi, thứ năm chị gửi.
[04:15] Tôi: Còn chuyện host website giới thiệu, ai làm chưa?
[04:22] Người khác: Chưa ai nhận, em cũng chưa biết dùng Vơ sồ hay Cloud flare.
[04:33] Tôi: Để tính sau đi. Vậy nha, họp tới đây thôi.
";

const GLOSSARY: &str = "Supabase, Firebase, PostHog, Stripe, Vercel, Cloudflare, merge pull request, Hạnh, Khoa";

fn main() -> anyhow::Result<()> {
    let ready = state();
    println!("state: {ready:?}");
    anyhow::ensure!(ready == ClaudeState::Ready, "Claude Code is not ready");

    let given = std::env::args().nth(1).map(PathBuf::from);
    let dir = given.clone().unwrap_or_else(|| std::env::temp_dir().join(format!("recap-try-{}", std::process::id())));
    std::fs::create_dir_all(&dir)?;
    if !dir.join("transcript.md").exists() {
        std::fs::write(dir.join("transcript.md"), SAMPLE)?;
    }

    let run = || -> anyhow::Result<()> {
        let cancel = Cancel::default();
        let mut stream = |text: &str| {
            print!("{text}");
            let _ = std::io::stdout().flush();
        };

        println!("\n=== recap");
        let start = Instant::now();
        recap(&dir, GLOSSARY, &cancel, &mut stream)?;
        println!("\n--- {:.1?}\n{}", start.elapsed(), std::fs::read_to_string(dir.join("recap.md"))?);

        for question in [
            "Ai gắn PostHog và hạn khi nào?",
            "Sửa biên bản: thêm việc cần làm cho Tôi là chọn chỗ host website trước thứ Sáu.",
        ] {
            println!("\n=== chat: {question}");
            let start = Instant::now();
            // No answers are sent: a turn that asks for something would wait until stopped.
            let (_answers, receiver) = std::sync::mpsc::channel();
            let turn = Turn { text: question, model: None, mode: "acceptEdits" };
            chat(&dir, &turn, &Control::default(), &receiver, &mut |event| {
                if let Event::Text(text) = event {
                    stream(&text);
                }
            })?;
            println!("\n--- {:.1?}", start.elapsed());
        }
        println!("\n=== recap.md after the edit\n{}", std::fs::read_to_string(dir.join("recap.md"))?);
        Ok(())
    };
    let result = run();
    if given.is_none() {
        std::fs::remove_dir_all(&dir)?;
    }
    result
}
