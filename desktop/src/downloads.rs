//! Explicit saves for public links. Servo does not expose a download stream here.
//! Use Windows curl without a shell, browser cookies or a curl config.
use super::*;
use std::{
    fs, io,
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows_sys::Win32::UI::Controls::Dialogs::*;

pub fn start(state: &mut State, url: Url) {
    if !library::safe(&url) {
        return;
    }
    let mut buf = vec![0u16; 32768];
    let title = format!(
        "Save from {} — choose a new file name",
        url.host_str().unwrap_or("")
    );
    let title: Vec<_> = title.encode_utf16().chain([0]).collect();
    let name = url
        .path_segments()
        .and_then(|mut p| p.next_back())
        .filter(|s| {
            !s.is_empty()
                && !s.starts_with('.')
                && s.len() < 150
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        })
        .unwrap_or("download.bin");
    for (slot, c) in buf.iter_mut().zip(name.encode_utf16()) {
        *slot = c;
    }
    // The user controls the destination. Never replace an existing file.
    unsafe {
        let mut d: OPENFILENAMEW = std::mem::zeroed();
        d.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        d.hwndOwner = handle(&state.parent);
        d.lpstrTitle = title.as_ptr();
        d.lpstrFile = buf.as_mut_ptr();
        d.nMaxFile = buf.len() as u32;
        d.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
        if GetSaveFileNameW(&mut d) == 0 {
            return;
        }
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let path = PathBuf::from(std::ffi::OsString::from_wide(&buf[..end]));
    if path.exists()
        || !path.is_absolute()
        || path
            .file_name()
            .is_none_or(|n| n.to_string_lossy().contains(':'))
    {
        state
            .bar
            .error("Choose a new file name. Carbon will not replace an existing file.");
        return;
    }
    let proxy = state.surface.proxy.clone();
    state.downloads.push((path.clone(), "Downloading".into()));
    let index = state.downloads.len() - 1;
    std::thread::spawn(move || {
        let result = download(&url, &path).map_err(|e| e.to_string());
        let _ = proxy.send_event(Action::Downloaded(index, result));
    });
}

pub(super) fn download(url: &Url, path: &Path) -> io::Result<()> {
    let root = std::env::var_os("SystemRoot")
        .ok_or_else(|| io::Error::other("Windows folder unavailable"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = path.with_file_name(format!("carbon-{}-{stamp}.part", std::process::id()));
    let out = fs::File::create_new(&temp)?;
    let result = (|| {
        let protocol = if url.scheme() == "https" {
            "=https"
        } else {
            "=http,https"
        };
        let status = Command::new(PathBuf::from(root).join("System32/curl.exe"))
            .args([
                "--disable",
                "--globoff",
                "--fail",
                "--silent",
                "--location",
                "--proto",
                protocol,
                "--proto-redir",
                protocol,
                "--connect-timeout",
                "20",
                "--max-time",
                "1800",
                "--url",
                url.as_str(),
            ])
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(Stdio::null())
            .status()?;
        if !status.success() {
            return Err(io::Error::other(
                "Transfer failed. Try Carbon Compatibility for sign-in or generated downloads.",
            ));
        }
        // Mark the file as downloaded before exposing the final name.
        let mut zone = temp.as_os_str().to_owned();
        zone.push(":Zone.Identifier");
        fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
        fs::hard_link(&temp, path)
    })();
    let _ = fs::remove_file(&temp);
    result
}
