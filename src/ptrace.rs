use std::{io, ptr};

use anyhow::{Context, Result, bail};

pub struct TraceGuard {
    pid: i32,
}

impl TraceGuard {
    pub fn attach(pid: i32) -> Result<Self> {
        let ptrace_result = unsafe {
            libc::ptrace(
                libc::PTRACE_ATTACH,
                pid,
                ptr::null_mut::<libc::c_void>(),
                ptr::null_mut::<libc::c_void>(),
            )
        };
        if ptrace_result == -1 {
            return Err(io::Error::last_os_error()).context("ptrace attach failed");
        }

        let mut status = 0;
        let wait_result = unsafe { libc::waitpid(pid, &mut status, 0) };
        if wait_result == -1 {
            let err = io::Error::last_os_error();
            detach(pid);
            return Err(err).context("waitpid after ptrace attach failed");
        }

        if !libc::WIFSTOPPED(status) {
            detach(pid);
            bail!("target did not stop after ptrace attach");
        }

        Ok(Self { pid })
    }
}

impl Drop for TraceGuard {
    fn drop(&mut self) {
        detach(self.pid);
    }
}

fn detach(pid: i32) {
    unsafe {
        libc::ptrace(
            libc::PTRACE_DETACH,
            pid,
            ptr::null_mut::<libc::c_void>(),
            ptr::null_mut::<libc::c_void>(),
        );
    }
}
