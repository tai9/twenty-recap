//! What Windows needs to run the CLI: a job that holds its process tree, and a hidden console for the handover.
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString, c_void};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::RawHandle;
use std::path::Path;
use std::ptr::null;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_CONSOLE, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, GetExitCodeProcess,
    PROCESS_INFORMATION, ResumeThread, STARTF_USESHOWWINDOW, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// A process and everything it starts.
pub struct Job(HANDLE);

// SAFETY: a job handle may be used from any thread.
unsafe impl Send for Job {}

impl Job {
    /// With `kill_on_close` the tree dies with this value, and also when the app itself dies, since Windows closes
    /// the handle then.
    pub fn new(kill_on_close: bool) -> io::Result<Job> {
        // SAFETY: no name and no security attributes: the handle is private and not inherited.
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Job(handle);
        if kill_on_close {
            job.limit(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)?;
        }
        Ok(job)
    }

    /// Closing the job then leaves what is still in it running.
    pub fn release(&self) {
        // Failing would mean those processes end with the job, which there is nothing to do about.
        let _ = self.limit(0);
    }

    fn limit(&self, flags: u32) -> io::Result<()> {
        // SAFETY: all zeroes is a valid value of this plain struct, and its size is passed along.
        let set = unsafe {
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = flags;
            SetInformationJobObject(
                self.0,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast::<c_void>(),
                size_of_val(&limits) as u32,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn assign(&self, process: RawHandle) -> io::Result<()> {
        // SAFETY: both handles are open.
        if unsafe { AssignProcessToJobObject(self.0, process as HANDLE) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn kill(&self) {
        // SAFETY: the handle is open.
        unsafe { TerminateJobObject(self.0, 1) };
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Runs `exe` with a console of its own that is never shown, and its standard handles left to that console, so
/// that it sees a terminal. Returns whether it succeeded; None when it had to be killed after `timeout`.
///
/// `args` must hold no quotes, spaces or trailing backslashes: they are joined as they are.
pub fn run_in_hidden_console(
    exe: &Path,
    args: &[&str],
    dir: &Path,
    env: impl Iterator<Item = (OsString, OsString)>,
    timeout: Duration,
) -> io::Result<Option<bool>> {
    let application = wide(exe.as_os_str());
    // A Windows path cannot contain a quote, so quoting the program is all it takes.
    let mut command = OsString::from("\"");
    command.push(exe);
    command.push("\" ");
    command.push(args.join(" "));
    let mut command = wide(&command);
    let dir = wide(dir.as_os_str());
    // The block is expected to be sorted by name without case.
    let env: BTreeMap<String, (OsString, OsString)> =
        env.map(|(k, v)| (k.to_string_lossy().to_uppercase(), (k, v))).collect();
    let mut block: Vec<u16> = Vec::new();
    for (key, value) in env.values() {
        block.extend(key.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);

    // Held only to stop it on timeout: the Claude Desktop it may start must outlive this call.
    let job = Job::new(false)?;
    // SAFETY: every string is nul terminated and lives through the call; `command` is writable as required.
    unsafe {
        let mut startup: STARTUPINFOW = std::mem::zeroed();
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        startup.dwFlags = STARTF_USESHOWWINDOW;
        startup.wShowWindow = SW_HIDE as u16;
        let mut process: PROCESS_INFORMATION = std::mem::zeroed();
        let created = CreateProcessW(
            application.as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NEW_CONSOLE | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED,
            block.as_ptr().cast::<c_void>(),
            dir.as_ptr(),
            &startup,
            &mut process,
        );
        if created == 0 {
            return Err(io::Error::last_os_error());
        }
        let contained = job.assign(process.hProcess as RawHandle).is_ok();
        ResumeThread(process.hThread);
        let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        let outcome = if WaitForSingleObject(process.hProcess, millis) == WAIT_OBJECT_0 {
            let mut code = 1;
            GetExitCodeProcess(process.hProcess, &mut code);
            Some(code == 0)
        } else {
            if contained {
                job.kill();
            } else {
                TerminateProcess(process.hProcess, 1);
            }
            None
        };
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
        Ok(outcome)
    }
}
