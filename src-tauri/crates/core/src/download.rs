//! Downloads a speech model with the system's curl.
use crate::languages::Model;
use anyhow::{Context, Result, anyhow, bail};
use flate2::read::GzDecoder;
use recap_lang::{tr, trf};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The models at the commit the hashes in `languages::MODELS` were made from.
pub const SOURCE: &str = "https://raw.githubusercontent.com/tai9/tinyasr/ded454fb883c967cbb970a866170ada4b7f85fc9/models";

/// The ending of files that are not finished.
const PART: &str = "part";

/// Blocking. Puts `model` into `folder`, checked and unpacked; a file of that name is always whole. `on_progress` gets the
/// bytes received so far. Raising `cancel` ends it with an error.
pub fn fetch(source: &str, model: &Model, folder: &Path, cancel: &AtomicBool, on_progress: &mut dyn FnMut(u64)) -> Result<()> {
    fs::create_dir_all(folder).map_err(not_saved)?;
    let packed = Part(folder.join(format!("{}.gz.{PART}", model.file)));
    let unpacked = Part(folder.join(format!("{}.{PART}", model.file)));
    receive(&format!("{source}/{}.gz", model.file), &packed.0, cancel, on_progress)?;
    // Before anything looks inside it.
    if sha256(&packed.0).map_err(not_saved)? != model.gz_sha256 {
        bail!(tr!(
            "The language that was downloaded is damaged, so it was not used. Try again.",
            "Ngôn ngữ vừa tải về bị hỏng nên không được dùng. Hãy thử lại."
        ));
    }
    unpack(&packed.0, &unpacked.0).map_err(not_saved)?;
    if cancel.load(Ordering::SeqCst) {
        bail!(cancelled());
    }
    fs::rename(&unpacked.0, folder.join(model.file)).map_err(not_saved)
}

/// Removes what a download left behind when the app was killed.
pub fn clean(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|e| e == PART) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// An unfinished file, gone when this is.
struct Part(PathBuf);
impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Never leaves curl running.
struct Curl(Child);
impl Drop for Curl {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn receive(url: &str, to: &Path, cancel: &AtomicBool, on_progress: &mut dyn FnMut(u64)) -> Result<()> {
    let mut command = Command::new(curl_path());
    // -q: the user's own .curlrc must not change what this does. It gives up after half a minute without data.
    command.args(["-q", "--fail", "--silent", "--connect-timeout", "20", "--speed-limit", "1", "--speed-time", "30", "--output"]);
    command.arg(to).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    let _ = fs::remove_file(to);
    let mut curl = Curl(command.spawn().context(tr!("Could not start the download", "Không bắt đầu tải được"))?);
    let mut last = 0;
    loop {
        if cancel.load(Ordering::SeqCst) {
            bail!(cancelled());
        }
        let ended = curl.0.try_wait()?;
        let received = fs::metadata(to).map_or(0, |m| m.len());
        if received != last {
            last = received;
            on_progress(received);
        }
        match ended {
            None => std::thread::sleep(Duration::from_millis(100)),
            Some(status) if status.success() => return Ok(()),
            Some(status) => return Err(failure(status.code().unwrap_or(-1))),
        }
    }
}

/// By full path, so that no other curl is picked up.
fn curl_path() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\curl.exe")
    } else {
        "/usr/bin/curl".into()
    }
}

/// What curl's exit code means to the user.
fn failure(code: i32) -> anyhow::Error {
    match code {
        23 => not_saved(ErrorKind::StorageFull.into()),
        22 => anyhow!(tr!("Could not download the language: the server refused it. Try again later.", "Không tải được ngôn ngữ: máy chủ từ chối. Hãy thử lại sau.")),
        _ => anyhow!(trf!(
            "Could not download the language. Check your internet connection and try again. (curl {code})",
            "Không tải được ngôn ngữ. Hãy kiểm tra kết nối mạng rồi thử lại. (curl {code})"
        )),
    }
}

fn not_saved(e: io::Error) -> anyhow::Error {
    if e.kind() == ErrorKind::StorageFull {
        return anyhow!(tr!("Could not save the language: the disk may be full. Free up some space and try again.", "Không lưu được ngôn ngữ: ổ đĩa có thể đã đầy. Hãy giải phóng dung lượng rồi thử lại."));
    }
    anyhow!(trf!("Could not save the language: {e}", "Không lưu được ngôn ngữ: {e}"))
}

fn cancelled() -> &'static str {
    tr!("The download was cancelled.", "Đã huỷ tải xuống.")
}

fn sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => hash.update(&buffer[..n]),
        }
    }
}

fn unpack(from: &Path, to: &Path) -> io::Result<()> {
    let mut out = File::create(to)?;
    io::copy(&mut GzDecoder::new(File::open(from)?), &mut out)?;
    // On the disk before it gets its real name.
    out.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicU64;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("recap-download-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Tmp(dir)
        }
        fn files(&self) -> Vec<String> {
            fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const TEXT: &[u8] = b"a speech model";

    fn packed() -> Vec<u8> {
        let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
        gz.write_all(TEXT).unwrap();
        gz.finish().unwrap()
    }

    /// Hashes `gz` with the code under test, against a hash made elsewhere in `the_hash_is_sha256`.
    fn model(gz: &[u8]) -> Model {
        let hash: String = Sha256::digest(gz).iter().map(|b| format!("{b:02x}")).collect();
        Model { file: "xx.tzf", gz_bytes: gz.len() as u64, gz_sha256: hash.leak() }
    }

    /// Answers one request with `status` and `body`; `stall` then keeps the connection open with the last byte missing.
    fn serve(status: &'static str, body: Vec<u8>, stall: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/models", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 2048];
            let n = stream.read(&mut request).unwrap();
            assert!(request[..n].starts_with(b"GET /models/xx.tzf.gz "));
            write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
            stream.write_all(&body[..body.len() - usize::from(stall)]).unwrap();
            if stall {
                // Until curl is gone.
                let _ = stream.read(&mut request);
            }
        });
        url
    }

    fn get(url: &str, model: &Model, folder: &Path) -> Result<()> {
        fetch(url, model, folder, &AtomicBool::new(false), &mut |_| {})
    }

    #[test]
    fn a_download_is_checked_unpacked_and_named_last() {
        let tmp = Tmp::new("ok");
        let gz = packed();
        let seen = AtomicU64::new(0);
        fetch(&serve("200 OK", gz.clone(), false), &model(&gz), &tmp.0, &AtomicBool::new(false), &mut |n| {
            assert!(n > seen.swap(n, Ordering::SeqCst));
            assert!(!tmp.0.join("xx.tzf").exists());
        })
        .unwrap();
        assert_eq!(seen.into_inner(), gz.len() as u64);
        assert_eq!(fs::read(tmp.0.join("xx.tzf")).unwrap(), TEXT);
        assert_eq!(tmp.files(), ["xx.tzf"]);
    }

    #[test]
    fn a_wrong_checksum_leaves_nothing() {
        let tmp = Tmp::new("sum");
        let error = get(&serve("200 OK", packed(), false), &model(b"something else"), &tmp.0).unwrap_err();
        assert!(error.to_string().contains("damaged"), "{error}");
        assert!(tmp.files().is_empty());
    }

    #[test]
    fn cancelling_stops_curl_and_leaves_nothing() {
        let tmp = Tmp::new("cancel");
        // More than curl holds back before it writes.
        let gz = vec![7; 1 << 20];
        let cancel = AtomicBool::new(false);
        let url = serve("200 OK", gz.clone(), true);
        let error = fetch(&url, &model(&gz), &tmp.0, &cancel, &mut |_| cancel.store(true, Ordering::SeqCst)).unwrap_err();
        assert_eq!(error.to_string(), "The download was cancelled.");
        assert!(tmp.files().is_empty());
    }

    #[test]
    fn what_went_wrong_is_said() {
        let tmp = Tmp::new("errors");
        let said = |url: &str| get(url, &model(&packed()), &tmp.0).unwrap_err().to_string();
        assert!(said(&serve("404 Not Found", b"no".to_vec(), false)).contains("server refused"));
        // Nobody listens there any more.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(said(&format!("http://{closed}")).contains("internet connection"));
        assert!(failure(23).to_string().contains("disk may be full"));
        assert!(tmp.files().is_empty());
    }

    #[test]
    fn a_killed_download_is_cleaned_up_and_the_finished_models_stay() {
        let tmp = Tmp::new("clean");
        fs::create_dir_all(&tmp.0).unwrap();
        for name in ["fr-de.tzf", "ja.tzf.part", "ja.tzf.gz.part"] {
            fs::write(tmp.0.join(name), "x").unwrap();
        }
        clean(&tmp.0);
        clean(Path::new("/nonexistent"));
        assert_eq!(tmp.files(), ["fr-de.tzf"]);
    }

    #[test]
    fn the_hash_is_sha256() {
        let tmp = Tmp::new("hash");
        fs::create_dir_all(&tmp.0).unwrap();
        fs::write(tmp.0.join("x"), "abc").unwrap();
        assert_eq!(sha256(&tmp.0.join("x")).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
