// SPDX-License-Identifier: AGPL-3.0-only
//! Windows Job Object wrapper so every spawned agent process tree is terminated cleanly when
//! cancelled or when Beryl exits (ported from Zeron's `windows_process::Job`, MIT; see NOTICE).

#[cfg(windows)]
mod imp {
    use std::io;
    use std::mem::size_of;
    use std::os::windows::io::RawHandle;

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        TerminateJobObject,
    };

    pub struct ProcessJob(HANDLE);

    // SAFETY: A Windows Job Object HANDLE is thread-safe for assignment, termination, and closing.
    unsafe impl Send for ProcessJob {}
    unsafe impl Sync for ProcessJob {}

    impl ProcessJob {
        pub fn new() -> io::Result<Self> {
            // SAFETY: Standard Win32 CreateJobObjectW with null security attributes and anonymous name.
            let handle = unsafe { CreateJobObjectW(None, None) }.map_err(io::Error::other)?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `info` is valid for the size passed to SetInformationJobObject.
            if let Err(err) = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            } {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(io::Error::other(err));
            }
            Ok(Self(handle))
        }

        pub fn assign_raw_handle(&self, process: RawHandle) -> io::Result<()> {
            // SAFETY: Caller passes a valid process handle from a live tokio/std Child.
            unsafe { AssignProcessToJobObject(self.0, HANDLE(process)) }.map_err(io::Error::other)
        }

        pub fn terminate(&self) {
            // SAFETY: Valid Job Object handle; ignore error if processes already exited.
            unsafe {
                let _ = TerminateJobObject(self.0, 1);
            }
        }
    }

    impl Drop for ProcessJob {
        fn drop(&mut self) {
            // SAFETY: Owns the handle exclusively.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::io;

    pub struct ProcessJob;

    impl ProcessJob {
        pub fn new() -> io::Result<Self> {
            Ok(Self)
        }
        pub fn terminate(&self) {}
    }
}

pub use imp::ProcessJob;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_object_constructs_and_drops_cleanly() {
        let job = ProcessJob::new().expect("create job object");
        job.terminate();
    }
}
