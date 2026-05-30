use std::{fs, path::Path, path::PathBuf};

use anyhow::{Context, Result};

#[derive(Clone, Debug)]
pub struct ProcessInfo {
    pub pid: i32,
    pub name: String,
    pub args: String,
}

pub fn list_processes() -> Result<Vec<ProcessInfo>> {
    let mut processes = Vec::new();

    for entry in fs::read_dir("/proc").context("failed to read /proc")? {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        let Ok(pid) = file_name.parse::<i32>() else {
            continue;
        };

        let proc_dir = PathBuf::from("/proc").join(file_name);
        let name = read_comm(&proc_dir).unwrap_or_else(|| "<unknown>".to_string());
        let args = read_cmdline(&proc_dir).unwrap_or_else(|| name.clone());
        processes.push(ProcessInfo { pid, name, args });
    }

    processes.sort_by_key(|process| process.pid);
    Ok(processes)
}

fn read_comm(proc_dir: &std::path::Path) -> Option<String> {
    fs::read_to_string(proc_dir.join("comm"))
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

fn read_cmdline(proc_dir: &Path) -> Option<String> {
    let bytes = fs::read(proc_dir.join("cmdline")).ok()?;
    let args: Vec<String> = bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect();

    (!args.is_empty()).then(|| args.join(" "))
}
