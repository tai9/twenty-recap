//! What differs between the systems: opening things with them, and the free disk space.
use anyhow::{Result, bail};
use recap_capture::Kind;
use recap_lang::tr;
use std::path::Path;
use std::time::Duration;

#[cfg(not(windows))]
mod system {
    use super::*;
    use anyhow::Context;
    use std::ffi::OsStr;

    fn run(args: &[&OsStr]) -> Result<()> {
        let status = std::process::Command::new("open").args(args).status().context(tr!("Could not open it", "Không mở được"))?;
        if !status.success() {
            bail!(tr!("Could not open it.", "Không mở được."));
        }
        Ok(())
    }

    pub fn open(path: &Path) -> Result<()> {
        run(&[path.as_os_str()])
    }

    pub fn open_url(url: &str) -> Result<()> {
        run(&[url.as_ref()])
    }

    /// Fails by itself when Claude Desktop is not installed.
    pub fn open_link_to_desktop(url: &str) -> Result<()> {
        open_url(url)
    }

    pub fn reveal(path: &Path) -> Result<()> {
        run(&["-R".as_ref(), path.as_os_str()])
    }

    pub fn open_privacy_settings(kind: Kind) -> Result<()> {
        let pane = match kind {
            Kind::Screen => "Privacy_ScreenCapture",
            Kind::Mic => "Privacy_Microphone",
        };
        open_url(&format!("x-apple.systempreferences:com.apple.preference.security?{pane}"))
    }

    /// Time since the computer started, without the time it slept.
    pub fn awake() -> Duration {
        #[cfg(target_os = "macos")]
        const CLOCK: libc::clockid_t = libc::CLOCK_UPTIME_RAW;
        #[cfg(not(target_os = "macos"))]
        const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
        let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: only fills in `now`.
        unsafe { libc::clock_gettime(CLOCK, &mut now) };
        Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
    }

    /// On a disk image, or where macOS runs an app that was never moved out of Downloads.
    #[cfg(target_os = "macos")]
    pub fn read_only(path: &Path) -> bool {
        use std::os::unix::ffi::OsStrExt;
        let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return true };
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        unsafe { libc::statvfs(path.as_ptr(), &mut s) != 0 || s.f_flag & libc::ST_RDONLY != 0 }
    }

    #[cfg(unix)]
    pub fn free_bytes(path: &Path) -> u64 {
        use std::os::unix::ffi::OsStrExt;
        let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return 0 };
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(path.as_ptr(), &mut s) } != 0 {
            return 0;
        }
        s.f_bavail as u64 * s.f_frsize as u64
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::ptr::null;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
    use windows_sys::Win32::UI::Shell::{ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW, ShellExecuteW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain([0]).collect()
    }

    /// What a double click does: no command line is involved, so nothing in the target is interpreted.
    fn shell_open(target: &OsStr) -> Result<()> {
        let (verb, target) = (wide("open".as_ref()), wide(target));
        // SAFETY: the strings are nul terminated; COM is released on the thread that set it up.
        let result = unsafe {
            let com = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
            let result = ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), null(), null(), SW_SHOWNORMAL);
            if com >= 0 {
                CoUninitialize();
            }
            result as usize
        };
        // Up to 32 is an error code.
        if result <= 32 {
            bail!(recap_lang::trf!("Could not open it (code {result}).", "Không mở được (mã {result})."));
        }
        Ok(())
    }

    pub fn open(path: &Path) -> Result<()> {
        shell_open(path.as_os_str())
    }

    pub fn open_url(url: &str) -> Result<()> {
        shell_open(url.as_ref())
    }

    /// Keeps the computer from going to sleep for as long as this thread runs.
    pub fn keep_awake() {
        use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
        // SAFETY: only sets flags of this thread.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
    }

    /// Time since the computer started, without the time it slept.
    pub fn awake() -> Duration {
        let mut now = 0;
        // SAFETY: only fills in `now`, in units of 100 ns.
        unsafe { windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime(&mut now) };
        Duration::from_nanos(now.saturating_mul(100))
    }

    /// Windows reports success for a link nothing handles, after asking the user to find an app.
    pub fn open_link_to_desktop(url: &str) -> Result<()> {
        let mut name = [0u16; 512];
        let mut length = name.len() as u32;
        let protocol = wide("claude".as_ref());
        open_url(url)?;
        // SAFETY: the buffer and its length belong together, and the strings are nul terminated.
        let found = unsafe {
            AssocQueryStringW(ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME, protocol.as_ptr(), null(), name.as_mut_ptr(), &mut length)
        };
        if found < 0 {
            bail!(tr!("No app on this computer can open this link.", "Máy chưa có ứng dụng mở được link này."));
        }
        Ok(())
    }

    pub fn reveal(path: &Path) -> Result<()> {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        // Explorer reads its own command line, so the path is quoted by hand; it cannot contain a quote.
        let mut argument = std::ffi::OsString::from("/select,\"");
        argument.push(dunce::simplified(path));
        argument.push("\"");
        // Its exit code says nothing: it is 1 even when it worked.
        std::process::Command::new(Path::new(&windows).join("explorer.exe")).raw_arg(argument).spawn()?;
        Ok(())
    }

    pub fn open_privacy_settings(kind: Kind) -> Result<()> {
        open_url(match kind {
            Kind::Screen => "ms-settings:privacy",
            Kind::Mic => "ms-settings:privacy-microphone",
        })
    }

    pub fn free_bytes(path: &Path) -> u64 {
        let path = wide(path.as_os_str());
        let mut free = 0;
        // SAFETY: the path is nul terminated and only one number is asked for.
        if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
            return 0;
        }
        free
    }
}

#[cfg(windows)]
pub use system::keep_awake;
pub use system::{awake, free_bytes, open, open_link_to_desktop, open_privacy_settings, open_url, reveal};
#[cfg(target_os = "macos")]
pub use system::read_only;
