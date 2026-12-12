//! Put the still-suspended provider in a private kill-on-close Job before
//! any provider code can spawn descendants. No process name or PID tree kills.
use std::{
    mem::{size_of, zeroed},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::Child,
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::{Diagnostics::ToolHelp::*, JobObjects::*, Threading::*},
};
const FAIL: &str = "Windows 无法建立进程组。已停止任务，不降级为无监管执行。";

pub fn enroll(child: &Child) -> Result<OwnedHandle, &'static str> {
    // SAFETY: kernel handles are validated before ownership transfer and
    // remain live across calls. The snapshot contains only thread metadata.
    unsafe {
        let raw = CreateJobObjectW(null(), null());
        if raw.is_null() {
            return Err(FAIL);
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
            || AssignProcessToJobObject(raw, child.as_raw_handle()) == 0
        {
            return Err(FAIL);
        }
        // std::process::Child doesn't expose the initial thread handle.
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err(FAIL);
        }
        let _snapshot = OwnedHandle::from_raw_handle(snap);
        let mut entry: THREADENTRY32 = zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut ok = Thread32First(snap, &mut entry);
        while ok != 0 {
            if entry.th32OwnerProcessID == child.id() {
                let h = OpenThread(
                    THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
                    0,
                    entry.th32ThreadID,
                );
                if h.is_null() {
                    return Err(FAIL);
                }
                let _thread = OwnedHandle::from_raw_handle(h);
                if GetProcessIdOfThread(h) != child.id() || ResumeThread(h) != 1 {
                    return Err(FAIL);
                }
                return Ok(job);
            }
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            ok = Thread32Next(snap, &mut entry);
        }
    }
    Err(FAIL)
}
