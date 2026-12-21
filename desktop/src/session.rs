//! A profile's first window owns its session until the window closes.
//! Checkpoint only tab changes, never animation frames or playback positions.
use crate::library;
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};
use url::Url;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub url: Option<Url>,
    pub muted: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub tabs: Vec<Saved>,
    pub active: usize,
}
impl Snapshot {
    fn encode(&self, clean: bool) -> String {
        let mut text = format!(
            "Carbon1 {} {} {}\n",
            if clean { "closed" } else { "running" },
            self.active,
            self.tabs.len()
        );
        for tab in &self.tabs {
            text.push(if tab.muted { '1' } else { '0' });
            text.push(' ');
            if let Some(url) = tab.url.as_ref().filter(|u| library::safe(u)) {
                text.push_str(url.as_str());
            }
            text.push('\n');
        }
        text
    }
    fn decode(text: &str) -> Option<(Self, bool)> {
        let mut lines = text.lines();
        let mut header = lines.next()?.split_whitespace();
        if header.next()? != "Carbon1" {
            return None;
        }
        let clean = match header.next()? {
            "closed" => true,
            "running" => false,
            _ => return None,
        };
        let active = header.next()?.parse::<usize>().ok()?;
        let count = header.next()?.parse::<usize>().ok()?;
        if active >= count || count > 4096 || header.next().is_some() {
            return None;
        }
        let mut tabs = Vec::new();
        for line in lines {
            let (m, address) = line.split_once(' ')?;
            let muted = match m {
                "1" => true,
                "0" => false,
                _ => return None,
            };
            tabs.push(Saved {
                url: Url::parse(address).ok().filter(library::safe),
                muted,
            });
        }
        (tabs.len() == count).then_some((Self { tabs, active }, clean))
    }
}
pub struct Session {
    path: PathBuf,
    _lock: Option<File>,
    last: String,
    pub failed: bool,
}
impl Session {
    #[cfg(test)]
    pub fn start(dir: &Path, accept: impl FnOnce(usize) -> bool) -> (Self, Snapshot) {
        Self::start_with_policy(dir, true, accept)
    }
    pub fn start_with_policy(
        dir: &Path,
        restore: bool,
        accept: impl FnOnce(usize) -> bool,
    ) -> (Self, Snapshot) {
        let path = dir.join("session.txt");
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("session.lock"))
            .ok()
            .filter(|f| f.try_lock().is_ok());
        let mut owner = Self {
            path,
            _lock: lock,
            last: String::new(),
            failed: false,
        };
        if owner._lock.is_none() {
            return (owner, Snapshot::default());
        }
        let previous = fs::read_to_string(&owner.path)
            .ok()
            .and_then(|s| Snapshot::decode(&s));
        let mut snapshot = Snapshot::default();
        if let Some((tabs, clean)) = previous {
            if (clean && restore) || (!clean && accept(tabs.tabs.len())) {
                snapshot = tabs;
            }
            // A crash during restore must offer recovery on the next launch.
            owner.save(&snapshot, false);
        }
        (owner, snapshot)
    }
    fn replace(&self, data: &str) -> io::Result<()> {
        let tmp = self.path.with_extension("tmp");
        let mut out = File::create(&tmp)?;
        out.write_all(data.as_bytes())?;

        drop(out);
        fs::rename(tmp, &self.path)
    }
    pub fn save(&mut self, snapshot: &Snapshot, clean: bool) {
        if self._lock.is_none() {
            return;
        }
        let data = snapshot.encode(clean);
        if self.last == data {
            return;
        }
        self.failed = self.replace(&data).is_err();
        if !self.failed {
            self.last = data;
        }
    }
}
#[cfg(test)]
mod checks {
    use super::*;
    fn sample() -> Snapshot {
        Snapshot {
            tabs: vec![
                Saved {
                    url: Url::parse("https://example.org/video?t=3").ok(),
                    muted: true,
                },
                Saved::default(),
            ],
            active: 1,
        }
    }
    #[test]
    fn preserves_order_and_rejects_partial_data() {
        let text = sample().encode(false);
        assert_eq!(Snapshot::decode(&text), Some((sample(), false)));
        assert!(Snapshot::decode(text.trim_end()).is_none());
        assert!(Snapshot::decode("Carbon1 closed 2 1\n0 \n").is_none());
        for bad in [
            "file:///a",
            "javascript:alert(1)",
            "https://u:p@example.org/",
        ] {
            let text = format!("Carbon1 closed 0 1\n0 {bad}\n");
            assert!(Snapshot::decode(&text).unwrap().0.tabs[0].url.is_none());
        }
    }
    #[test]
    fn normal_shutdown_and_crash_recovery() {
        let dir = std::env::temp_dir().join(format!(
            "CarbonSession-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let (mut s, _) = Session::start(&dir, |_| panic!());
        s.save(&sample(), true);
        let (mut other, blank) = Session::start(&dir, |_| panic!());
        assert!(blank.tabs.is_empty());
        other.save(&blank, true);
        drop(other);
        drop(s);
        let (s, t) = Session::start(&dir, |_| panic!());
        assert_eq!(t, sample());
        drop(s);
        let (s, t) = Session::start(&dir, |n| {
            assert_eq!(n, 2);
            true
        });
        assert_eq!(t, sample());
        drop(s);
        let (_, t) = Session::start(&dir, |_| false);
        assert!(t.tabs.is_empty());
        let (mut owner, _) = Session::start(&dir, |_| false);
        owner.save(&sample(), true);
        drop(owner);
        let (mut owner, blank) = Session::start_with_policy(&dir, false, |_| panic!());
        assert!(blank.tabs.is_empty());
        owner.save(&sample(), false);
        drop(owner);
        let (_, recovered) = Session::start_with_policy(&dir, false, |_| true);
        assert_eq!(recovered, sample());
        for n in ["session.txt", "session.lock"] {
            fs::remove_file(dir.join(n)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
