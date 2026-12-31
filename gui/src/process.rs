use crate::spec::Spec;
use std::io::{self, Read};
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::ptr::null;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
};

struct Job(OwnedHandle);

impl Job {
    fn new() -> io::Result<Self> {
        let raw = unsafe { CreateJobObjectW(null(), null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Self(unsafe { OwnedHandle::from_raw_handle(raw) });
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = unsafe {
            SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    fn start(&self, child: &Child) -> io::Result<()> {
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut found = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) };
        while found != 0 {
            if entry.th32OwnerProcessID == child.id() {
                let raw = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if raw.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
                match unsafe { ResumeThread(handle.as_raw_handle()) } {
                    1 => return Ok(()),
                    0 => (),
                    u32::MAX => return Err(io::Error::last_os_error()),
                    _ => return Err(io::Error::other("Unexpected CLI thread state")),
                }
            }
            found = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) };
        }
        Err(io::Error::other("No suspended CLI thread"))
    }
}

pub struct Task {
    job: Job,
    pub finished: Receiver<(Instant, io::Result<PathBuf>)>,
    pub stopping: bool,
}

impl Task {
    pub fn spawn(
        spec: Spec,
        on_line: impl Fn(String) + Send + 'static,
        on_finished: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        if spec.missing_json.is_some() {
            return Err("Choose an annotation source before starting.".into());
        }
        let cli = std::env::current_exe()
            .map_err(|error| error.to_string())?
            .with_file_name("pTermini.exe");
        if !cli.is_file() {
            return Err("Place pTermini.exe next to pTermini-GUI.exe.".into());
        }
        let job = Job::new().map_err(|error| format!("Cannot create task: {error}"))?;
        let mut child = Command::new(&cli)
            .current_dir(cli.parent().unwrap())
            .args(spec.args)
            .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Cannot start pTermini.exe: {error}"))?;
        if let Err(error) = job.start(&child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Cannot supervise pTermini.exe: {error}"));
        }
        let (sender, finished) = mpsc::sync_channel(1);
        let stderr = reader(child.stderr.take().unwrap(), on_line);
        thread::spawn(move || {
            let result = child.wait();
            let ended = Instant::now();
            let target = stderr.join().ok().flatten();
            let output = result.and_then(|status| {
                if !status.success() {
                    return Err(io::Error::other(format!("pTermini.exe failed ({status}).")));
                }
                let path = target
                    .ok_or_else(|| io::Error::other("Missing or invalid PTERMINI_FASTA marker."))?;
                if !path.is_file() {
                    return Err(io::Error::other(format!(
                        "Missing output: {}",
                        path.display()
                    )));
                }
                Ok(path)
            });
            if sender.send((ended, output)).is_ok() {
                on_finished();
            }
        });
        Ok(Self {
            job,
            finished,
            stopping: false,
        })
    }

    pub fn stop(&mut self) -> io::Result<()> {
        if !self.stopping {
            if unsafe { TerminateJobObject(self.job.0.as_raw_handle(), 0xC000013A) } == 0 {
                return Err(io::Error::last_os_error());
            }
            self.stopping = true;
        }
        Ok(())
    }
}

fn reader(
    mut input: impl Read + Send + 'static,
    on_line: impl Fn(String) + Send + 'static,
) -> thread::JoinHandle<Option<PathBuf>> {
    thread::spawn(move || {
        let mut chunk = [0; 4096];
        let mut pending = Vec::new();
        let mut target = None;
        let mut emit = |bytes: &[u8], whole_line: bool| {
            if whole_line && let Some(value) = bytes.strip_prefix(b"PTERMINI_FASTA=") {
                target = std::str::from_utf8(value)
                    .ok()
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute());
                return;
            }
            on_line(String::from_utf8_lossy(bytes).into_owned());
        };
        let mut after_cr = false;
        let mut continued = false;
        loop {
            match input.read(&mut chunk) {
                Ok(0) => break,
                Ok(count) => {
                    for &byte in &chunk[..count] {
                        if matches!(byte, b'\r' | b'\n') {
                            if byte != b'\n' || !after_cr {
                                emit(&pending, !continued);
                            }
                            pending.clear();
                            continued = false;
                        } else {
                            if pending.len() >= 16384
                                && (byte & 0xc0 != 0x80 || pending.len() >= 16388)
                            {
                                emit(&pending, false);
                                pending.clear();
                                continued = true;
                            }
                            pending.push(byte);
                        }
                        after_cr = byte == b'\r';
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    on_line(format!("Log read failed: {error}"));
                    return None;
                }
            }
        }
        if !pending.is_empty() {
            emit(&pending, !continued);
        }
        target
    })
}
