use std::{cmp::min, io};

use anyhow::{Context, Result, bail};

use crate::proc_maps::MapRegion;

const CHUNK_SIZE: usize = 1024 * 1024;
pub const MAX_RESULTS: usize = 100_000;

#[derive(Clone, Copy, Debug, Default)]
pub struct SearchProgress {
    pub scanned_bytes: u64,
    pub total_bytes: u64,
    pub found_count: usize,
}

pub fn search_process_with_progress(
    pid: i32,
    maps: &[MapRegion],
    needle: &[u8],
    mut on_progress: impl FnMut(SearchProgress),
    mut on_found: impl FnMut(&[u64]),
) -> Result<Vec<u64>> {
    if needle.is_empty() {
        return Ok(Vec::new());
    }
    let needle_len = needle.len();
    let mut results = Vec::new();
    let mut last_sent = 0;
    let mut carry = Vec::new();
    let total_bytes = maps.iter().map(|region| region.end - region.start).sum();
    let mut scanned_bytes = 0u64;

    for region in maps {
        let mut addr = region.start;
        carry.clear();

        while addr < region.end {
            let len = min(CHUNK_SIZE as u64, region.end - addr) as usize;
            let chunk = match read_exact(pid, addr, len) {
                Ok(chunk) => chunk,
                Err(_) => {
                    addr += len as u64;
                    scanned_bytes += len as u64;
                    carry.clear();
                    on_progress(SearchProgress {
                        scanned_bytes,
                        total_bytes,
                        found_count: results.len(),
                    });
                    continue;
                }
            };

            let mut scan = carry.clone();
            scan.extend_from_slice(&chunk);
            let base = addr.saturating_sub(carry.len() as u64);

            for (offset, window) in scan.windows(needle_len).enumerate() {
                if window == needle {
                    results.push(base + offset as u64);
                    if results.len() >= MAX_RESULTS {
                        if results.len() > last_sent {
                            on_found(&results[last_sent..]);
                        }
                        on_progress(SearchProgress {
                            scanned_bytes: total_bytes,
                            total_bytes,
                            found_count: results.len(),
                        });
                        return Ok(results);
                    }
                }
            }

            carry.clear();
            let keep = min(needle_len - 1, chunk.len());
            carry.extend_from_slice(&chunk[chunk.len() - keep..]);
            addr += len as u64;
            scanned_bytes += len as u64;

            if results.len() > last_sent {
                on_found(&results[last_sent..]);
                last_sent = results.len();
            }

            on_progress(SearchProgress {
                scanned_bytes,
                total_bytes,
                found_count: results.len(),
            });
        }
    }

    if results.len() > last_sent {
        on_found(&results[last_sent..]);
    }

    Ok(results)
}

pub fn read_exact(pid: i32, remote_addr: u64, len: usize) -> Result<Vec<u8>> {
    if len == 0 {
        return Ok(Vec::new());
    }

    let mut buf = vec![0u8; len];
    let local = libc::iovec {
        iov_base: buf.as_mut_ptr().cast(),
        iov_len: len,
    };
    let remote = libc::iovec {
        iov_base: remote_addr as usize as *mut libc::c_void,
        iov_len: len,
    };
    let read = unsafe { libc::process_vm_readv(pid, &local, 1, &remote, 1, 0) };
    if read == -1 {
        return Err(io::Error::last_os_error()).context("process_vm_readv failed");
    }
    if read as usize != len {
        bail!("short read: {read}/{len}");
    }
    Ok(buf)
}

pub fn write_exact(pid: i32, remote_addr: u64, bytes: &[u8]) -> Result<()> {
    let local = libc::iovec {
        iov_base: bytes.as_ptr() as *mut libc::c_void,
        iov_len: bytes.len(),
    };
    let remote = libc::iovec {
        iov_base: remote_addr as usize as *mut libc::c_void,
        iov_len: bytes.len(),
    };
    let written = unsafe { libc::process_vm_writev(pid, &local, 1, &remote, 1, 0) };
    if written == -1 {
        return Err(io::Error::last_os_error()).context("process_vm_writev failed");
    }
    if written as usize != bytes.len() {
        bail!("short write: {written}/{}", bytes.len());
    }
    Ok(())
}
