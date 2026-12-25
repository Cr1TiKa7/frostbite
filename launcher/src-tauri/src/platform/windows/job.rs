//! A program that starts itself again: Hustler does so at its first start and
//! when the game restarts, and its shader maker starts workers. The family is
//! every process of the job that runs the same program. A browser the game
//! opens also lands in the job, but neither keeps the session open nor is
//! closed with it.
use std::{
    mem::size_of,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::{CommandExt, ExitStatusExt},
    },
    process::{Child, Command, ExitStatus},
};

use anyhow::{Context, Result, ensure};
use windows::{
    Win32::{
        Foundation::{ERROR_MORE_DATA, FILETIME, HANDLE, WAIT_OBJECT_0},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
                Thread32Next,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_BASIC_PROCESS_ID_LIST,
                JobObjectBasicProcessIdList, QueryInformationJobObject,
            },
            Threading::{
                CREATE_NO_WINDOW, CREATE_SUSPENDED, GetExitCodeProcess, GetProcessTimes,
                OpenProcess, OpenThread, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, ResumeThread,
                THREAD_SUSPEND_RESUME, TerminateProcess, WaitForSingleObject,
            },
        },
    },
    core::PWSTR,
};

struct Member {
    pid: u32,
    /// Keeps the PID from being recycled, and the exit code readable.
    process: OwnedHandle,
}

impl Member {
    fn handle(&self) -> HANDLE {
        HANDLE(self.process.as_raw_handle())
    }

    fn ended(&self) -> bool {
        // SAFETY: the handle is owned by self and opened for synchronization.
        unsafe { WaitForSingleObject(self.handle(), 0) == WAIT_OBJECT_0 }
    }

    /// When it ended and with which code.
    fn end(&self) -> Result<(u64, u32)> {
        let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
        let mut code = 0;
        // SAFETY: the handle is owned by self, and every output is live.
        unsafe {
            GetProcessTimes(self.handle(), &mut created, &mut exited, &mut kernel, &mut user)?;
            GetExitCodeProcess(self.handle(), &mut code)?;
        }
        Ok((u64::from(exited.dwHighDateTime) << 32 | u64::from(exited.dwLowDateTime), code))
    }
}

fn image(process: HANDLE) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: the buffer is live and its length is given.
    unsafe {
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len)
    }
    .ok()?;
    Some(String::from_utf16_lossy(&path[..len as usize]).to_lowercase())
}

/// Lets the first thread of a process that was made suspended run.
fn resume(pid: u32) -> Result<()> {
    // SAFETY: plain system calls. Every handle is owned at once.
    unsafe {
        let threads = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)?;
        let _threads = OwnedHandle::from_raw_handle(threads.0);
        let mut entry = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        Thread32First(threads, &mut entry)?;
        while entry.th32OwnerProcessID != pid {
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            Thread32Next(threads, &mut entry).context("Finding the first thread")?;
        }
        let thread = OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID)?;
        let _thread = OwnedHandle::from_raw_handle(thread.0);
        ensure!(ResumeThread(thread) != u32::MAX, std::io::Error::last_os_error());
    }
    Ok(())
}

pub(super) struct Family {
    job: OwnedHandle,
    program: String,
    members: Vec<Member>,
}

impl Family {
    /// `command` as it has to be spawned for [`Family::adopt`].
    pub(super) fn suspended(command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW.0 | CREATE_SUSPENDED.0);
    }

    /// Puts the suspended child into a job before it can start anything, then lets it run.
    pub(super) fn adopt(child: &Child) -> Result<Self> {
        // SAFETY: plain system calls. The job's handle is owned at once.
        let job = unsafe { CreateJobObjectW(None, windows::core::PCWSTR::null()) }?;
        let mut family = Self {
            job: unsafe { OwnedHandle::from_raw_handle(job.0) },
            program: String::new(),
            members: Vec::new(),
        };
        let process = HANDLE(child.as_raw_handle());
        // SAFETY: both handles are live.
        unsafe { AssignProcessToJobObject(job, process) }?;
        family.program = image(process).context("Reading the program's path")?;
        family.find()?;
        resume(child.id())?;
        Ok(family)
    }

    fn pids(&self) -> Result<Vec<u32>> {
        let mut room = 64;
        loop {
            // The list is a header of two 32 bit counts, then the PIDs as machine words.
            let mut list = vec![0usize; 1 + room];
            // SAFETY: the buffer is aligned for the structure and as long as said.
            let done = unsafe {
                QueryInformationJobObject(
                    Some(HANDLE(self.job.as_raw_handle())),
                    JobObjectBasicProcessIdList,
                    list.as_mut_ptr().cast(),
                    (list.len() * size_of::<usize>()) as u32,
                    None,
                )
            };
            match done {
                Ok(()) => {
                    // SAFETY: Windows filled the header in.
                    let count = unsafe {
                        (*list.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>())
                            .NumberOfProcessIdsInList
                    };
                    return Ok(list[1..][..count as usize].iter().map(|&pid| pid as u32).collect());
                }
                Err(error) if error.code() == ERROR_MORE_DATA.to_hresult() && room < 1 << 16 => {
                    room *= 4;
                }
                Err(error) => return Err(error).context("Listing the engine's processes"),
            }
        }
    }

    /// Takes hold of members that were not there at the last look.
    fn find(&mut self) -> Result<()> {
        for pid in self.pids()? {
            if self.members.iter().any(|member| member.pid == pid) {
                continue;
            }
            let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
            // SAFETY: a plain system call. It can end between the list and this.
            let Ok(process) = (unsafe { OpenProcess(access, false, pid) }) else { continue };
            let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
            if image(HANDLE(process.as_raw_handle())).is_some_and(|path| path == self.program) {
                self.members.push(Member { pid, process });
            }
        }
        Ok(())
    }

    /// The end of the last one, once none runs any more.
    pub(super) fn end(&mut self) -> Result<Option<ExitStatus>> {
        self.find()?;
        if self.members.iter().any(|member| !member.ended()) {
            return Ok(None);
        }
        let ends = self.members.iter().map(Member::end).collect::<Result<Vec<_>>>()?;
        let (_, code) = ends.into_iter().max().context("The engine has no process")?;
        Ok(Some(ExitStatus::from_raw(code)))
    }

    pub(super) fn running(&self) -> impl Iterator<Item = u32> {
        self.members.iter().filter(|member| !member.ended()).map(|member| member.pid)
    }

    pub(super) fn kill(&self) -> Result<()> {
        for member in self.members.iter().filter(|member| !member.ended()) {
            // SAFETY: the handle was opened for this. It can end by itself meanwhile.
            if let Err(error) = unsafe { TerminateProcess(member.handle(), 1) }
                && !member.ended()
            {
                return Err(error).context("Stopping the engine");
            }
        }
        Ok(())
    }
}
