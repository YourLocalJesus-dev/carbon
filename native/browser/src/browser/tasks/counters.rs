//! The browser and its renderer descendants. No tab-to-process assumptions.
use std::{collections::HashMap, time::Instant};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
            PROCESS_MEMORY_COUNTERS_EX2 as Extended,
        },
        Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

#[derive(Default)]
pub(super) struct Meter {
    last: HashMap<(u32, u64), (Instant, u64)>,
}

struct Sample {
    born: u64,
    cpu: u64,
    commit: usize,
    private: Option<usize>,
}

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

fn sample(pid: u32) -> Option<Sample> {
    let extended;
    let mut mem = Extended::default();
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: output buffers match their indicated sizes. No handle escapes.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let times = GetProcessTimes(h, &mut created, &mut exited, &mut kernel, &mut user);
        mem.cb = size_of::<Extended>() as u32;
        extended = GetProcessMemoryInfo(h, (&raw mut mem).cast(), mem.cb) != 0;
        let ok = extended || {
            mem.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            GetProcessMemoryInfo(h, (&raw mut mem).cast(), mem.cb) != 0
        };
        CloseHandle(h);
        if !ok || times == 0 {
            return None;
        }
    }
    Some(Sample {
        born: ticks(created),
        cpu: ticks(kernel) + ticks(user),
        commit: mem.PrivateUsage,
        private: extended.then_some(mem.PrivateWorkingSetSize),
    })
}

// Windows returns a fixed UTF-16 buffer for every process on the machine.
// Compare the two ASCII filenames directly, without allocating a String per process.
fn image_matches(image: &[u16], name: &[u8]) -> bool {
    image.get(name.len()) == Some(&0)
        && image.iter().zip(name).all(|(&wide, ascii)| {
            u8::try_from(wide).is_ok_and(|byte| byte.eq_ignore_ascii_case(ascii))
        })
}

fn children() -> HashMap<u32, Vec<(u32, &'static str)>> {
    let mut tree = HashMap::<_, Vec<_>>::new();
    // SAFETY: check and close the snapshot, initialize the entry size before use.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return tree;
        }
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let label = if image_matches(&entry.szExeFile, b"msedgewebview2.exe") {
                Some("WebView2")
            } else if image_matches(&entry.szExeFile, b"carbon-native.exe") {
                Some("Carbon child")
            } else {
                None
            };
            if let Some(label) = label {
                tree.entry(entry.th32ParentProcessID)
                    .or_default()
                    .push((entry.th32ProcessID, label));
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    tree
}

fn percent(old: Option<&(Instant, u64)>, now: Instant, current: u64) -> Option<f64> {
    let &(start, ticks) = old?;
    let elapsed = now.duration_since(start).as_secs_f64();
    let delta = current.checked_sub(ticks)?;
    (elapsed > 0.).then(|| delta as f64 / 100_000. / elapsed)
}

fn usage(cpu: Option<f64>, ram: Option<usize>, commit: usize) -> String {
    let mib = |bytes: usize| format!("{:.1} MiB", bytes as f64 / 1048576.);
    let cpu = cpu.map_or_else(|| "â€”".into(), |p| format!("{p:.1}%"));
    let ram = ram.map_or_else(|| "â€”".into(), mib);
    format!("{cpu:>9} {ram:>13} {:>13}", mib(commit))
}

impl Meter {
    pub(super) fn read(&mut self) -> (String, Vec<String>) {
        let mut tree = children();
        let mut pending = vec![(std::process::id(), "Carbon", 0)];
        let mut next = HashMap::new();
        let mut rows = Vec::new();
        let mut cpu = Some(0.);
        let mut ram = Some(0usize);
        let mut commit = 0;
        while let Some((pid, name, parent_birth)) = pending.pop() {
            let Some(s) = sample(pid) else { continue };
            if s.born < parent_birth {
                continue;
            }
            let key = (pid, s.born);
            let now = Instant::now();
            if next.insert(key, (now, s.cpu)).is_some() {
                continue;
            }
            if let Some(children) = tree.remove(&pid) {
                pending.extend(
                    children
                        .into_iter()
                        .map(|(child, label)| (child, label, s.born)),
                );
            }
            let load = percent(self.last.get(&key), now, s.cpu);
            ram = ram.zip(s.private).map(|(a, b)| a + b);
            cpu = cpu.zip(load).map(|(a, b)| a + b);
            commit += s.commit;
            rows.push((
                pid,
                format!("{name:<14} {pid:>7} {}", usage(load, s.private, s.commit)),
            ));
        }
        self.last = next;
        rows.sort_by_key(|(pid, _)| *pid);
        let summary = format!(
            "{:<22} {}",
            format!("Total ({})", rows.len()),
            usage(cpu, ram, commit)
        );
        (summary, rows.into_iter().map(|(_, line)| line).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_image_names() {
        let matches = |file: &str| {
            image_matches(
                &file.encode_utf16().collect::<Vec<_>>(),
                b"carbon-native.exe",
            )
        };
        assert!(matches("Carbon-NATIVE.exe\0unused"));
        assert!(!matches("carbon-native.exe.bak\0"));
        assert!(!matches("carbon-native\0"));
        assert!(!matches("\u{163}arbon-native.exe\0"));
    }
    #[test]
    fn cpu_units_and_resets() {
        let start = Instant::now();
        let now = start + std::time::Duration::from_secs(2);
        assert_eq!(percent(Some(&(start, 0)), now, 30_000_000), Some(150.));
        assert_eq!(percent(None, now, 1), None);
        assert_eq!(percent(Some(&(start, 2)), now, 1), None);
    }
}
