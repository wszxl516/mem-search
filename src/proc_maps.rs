use std::{fs, path::PathBuf};

use anyhow::{Context, Result, anyhow};

#[derive(Clone, Debug)]
pub struct MapRegion {
    pub start: u64,
    pub end: u64,
}

pub fn proc_maps(pid: i32) -> Result<Vec<MapRegion>> {
    let path = PathBuf::from(format!("/proc/{pid}/maps"));
    let maps =
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut regions = Vec::new();

    for line in maps.lines() {
        let mut parts = line.split_whitespace();
        let range = parts
            .next()
            .ok_or_else(|| anyhow!("bad maps line: {line}"))?;
        let perms = parts
            .next()
            .ok_or_else(|| anyhow!("bad maps line: {line}"))?;
        if !perms.starts_with("rw") || perms.contains('s') {
            continue;
        }

        let Some((start, end)) = range.split_once('-') else {
            continue;
        };
        let start = u64::from_str_radix(start, 16)?;
        let end = u64::from_str_radix(end, 16)?;
        if end > start {
            regions.push(MapRegion { start, end });
        }
    }

    Ok(regions)
}
