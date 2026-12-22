//! Local pages and the small, versioned set of per-profile preferences.
use std::{
    fs,
    hash::{BuildHasher, RandomState},
    io,
    path::{Path, PathBuf},
};
use url::Url;

const ENGINES: [(&str, &str); 5] = [
    ("DuckDuckGo", "https://duckduckgo.com/"),
    ("Google", "https://www.google.com/search"),
    ("Brave Search", "https://search.brave.com/search"),
    ("Bing", "https://www.bing.com/search"),
    ("Ecosia", "https://www.ecosia.org/search"),
];
// Engine, palette, background, hide shortcuts, expanded sidebar, fresh startup.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Options([u8; 6]);

impl Options {
    fn parse(value: &str) -> Option<Self> {
        let mut bytes: [u8; 6] = value.as_bytes().try_into().ok()?;
        for (n, max) in bytes.iter_mut().zip([4, 3, 2, 1, 1, 1]) {
            *n = n.checked_sub(b'0')?;
            if *n > max {
                return None;
            }
        }
        Some(Self(bytes))
    }
    fn code(self) -> String {
        self.0.map(|v| char::from(b'0' + v)).iter().collect()
    }
    pub fn engine(self) -> (&'static str, &'static str) {
        ENGINES[self.0[0] as usize]
    }
    pub fn palette(self) -> usize {
        self.0[1] as usize
    }
    pub fn wide(self) -> bool {
        self.0[4] != 0
    }
    pub fn restore(self) -> bool {
        self.0[5] == 0
    }
    pub fn home_background(self) -> u32 {
        match self.0[2] {
            1 => [0xdeefeb, 0xede9fb, 0xfbe9db, 0xe3ebfa][self.palette() as usize],
            2 => 0x202430,
            _ => 0x385563,
        }
    }
    pub fn home(self) -> String {
        let (name, endpoint) = self.engine();
        let mut html = include_str!("newtab.html")
            .replace("https://duckduckgo.com/", endpoint)
            .replace("DuckDuckGo", name);
        let (ink, accent) = match self.palette() {
            1 => ("#302754", "#6042b0"),
            2 => ("#572f21", "#a34422"),
            3 => ("#192f53", "#2d539e"),
            _ => ("#143740", "#146559"),
        };
        let mut style =
            format!("button{{background:{accent}}} form:focus-within{{outline-color:{accent}}}");
        if self.0[2] != 0 {
            let bg = format!("#{:06x}", self.home_background());
            let ink = if self.0[2] == 2 { "#f6f7fb" } else { ink };
            style.push_str(&format!(
                "canvas{{display:none}}body{{background:{bg}}}h1,a{{color:{ink};text-shadow:none}}"
            ));
            if let (Some(start), Some(end)) = (html.find("<canvas"), html.find("</canvas>")) {
                html.replace_range(start..end + 9, "");
            }
            if let (Some(start), Some(end)) = (html.find("<script>"), html.find("</script>")) {
                html.replace_range(start..end + 9, "");
            }
        }
        if self.0[3] != 0 {
            style.push_str("nav{display:none}");
        }
        html.replace(
            "</style>",
            &format!("@media(forced-colors:none){{{style}}}</style>"),
        )
    }
}

pub fn data(html: &str) -> Url {
    let encoded = url::form_urlencoded::byte_serialize(html.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    Url::parse(&format!("data:text/html;charset=utf-8,{encoded}")).unwrap()
}

pub struct Settings {
    path: PathBuf,
    base: std::cell::OnceCell<Url>,
    pub options: Options,
}
impl Settings {
    pub fn read(profile: &Path) -> Options {
        fs::read_to_string(profile.join("settings.txt"))
            .ok()
            .and_then(|s| {
                let raw = s.trim();
                if let Some(v) = raw.strip_prefix("v1 ") {
                    Options::parse(&format!("{v}0"))
                } else {
                    Options::parse(raw.strip_prefix("v2 ")?)
                }
            })
            .unwrap_or_default()
    }
    pub fn load(profile: &Path) -> Self {
        let path = profile.join("settings.txt");
        let options = Self::read(profile);
        // A distinct document per browser window. Only the exact built-in page
        // can send preference updates. Never accept a site title alone.
        let base = Default::default();
        Self {
            path,
            base,
            options,
        }
    }
    fn base(&self) -> &Url {
        self.base.get_or_init(|| {
            let id = RandomState::new().hash_one("Carbon");
            data(&include_str!("settings.html").replace("@window@", &id.to_string()))
        })
    }
    pub fn resolve(&self, text: &str) -> Result<Url, &'static str> {
        let raw = text.trim();
        if !raw
            .get(..9)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("carbon://"))
        {
            return crate::library::resolve(text, self.options.engine().1);
        }
        let key = raw.trim_end_matches('/').to_ascii_lowercase();
        if let Some(route) = key.strip_prefix("carbon://") {
            if !matches!(route, "settings" | "privacy" | "terms" | "about") {
                return Err(
                    "Try carbon://settings, carbon://privacy, carbon://terms or carbon://about.",
                );
            }
            // Distinct documents make Back and Forward work even in engines
            // that restrict fragment navigation on data URLs.
            let mut url = Url::parse(&format!("{}%3C%21--{}--%3E", self.base(), route)).unwrap();
            url.set_fragment(Some(route));
            return Ok(url);
        }
        crate::library::resolve(text, self.options.engine().1)
    }
    pub fn address(&self, u: &Url) -> Option<&'static str> {
        if u.scheme() != "data" {
            return None;
        }
        let label = match u.fragment()? {
            "settings" => "carbon://settings",
            "privacy" => "carbon://privacy",
            "terms" => "carbon://terms",
            "about" => "carbon://about",
            _ => return None,
        };
        let suffix = u.as_str().strip_prefix(self.base.get()?.as_str())?;
        let route = u.fragment()?;
        (suffix == format!("%3C%21--{route}--%3E#{route}")).then_some(label)
    }
    pub fn link(&self, source: &Url, title: &str) -> Option<Url> {
        let route = title.strip_prefix("Carbon:open:")?;
        self.address(source)?;
        self.resolve(&format!("carbon://{route}")).ok()
    }
    fn store(&mut self, next: Options) -> io::Result<()> {
        if self.options == next {
            return Ok(());
        }
        let tmp = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, format!("v2 {}\n", next.code()))?;
        fs::rename(tmp, &self.path)?;
        self.options = next;
        Ok(())
    }
    pub fn sidebar(&mut self) -> io::Result<()> {
        let mut next = self.options;
        next.0[4] ^= 1;
        self.store(next)
    }
    pub fn receive(&mut self, url: &Url, title: &str) -> Option<String> {
        let page = self.address(url)?;
        let result = if title == "Carbon:ready" {
            ""
        } else {
            if page != "carbon://settings" {
                return None;
            }
            let next = Options::parse(title.strip_prefix("Carbon:save:")?)?;
            if self.store(next).is_ok() {
                "Saved"
            } else {
                "Could not save changes"
            }
        };
        Some(format!(
            "window.carbonSync?.('{}','{}')",
            self.options.code(),
            result
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_are_local_and_validated() {
        let dir = std::env::temp_dir().join(format!("carbon-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("settings.txt"), "v1 13201").unwrap();
        let mut s = Settings::load(&dir);
        assert_eq!(s.options.code(), "132010");
        let page = s.resolve("carbon://settings/").unwrap();
        assert_eq!(s.address(&page), Some("carbon://settings"));
        for bad in [
            "https://example.com/#settings",
            "data:text/html,hi#settings",
            "carbon://terms",
        ] {
            let u = s.resolve(bad).or_else(|_| Url::parse(bad)).unwrap();
            assert!(s.receive(&u, "Carbon:save:212110").is_none());
        }
        assert!(s.receive(&page, "Carbon:save:900000").is_none());
        s.receive(&page, "Carbon:save:212110").unwrap();
        let restored = Settings::load(&dir);
        assert_eq!(restored.options.code(), "212110");
        assert_eq!(
            restored.resolve("a & b").unwrap().as_str(),
            "https://search.brave.com/search?q=a+%26+b"
        );
        assert!(restored.options.home().contains("Search Brave Search"));
        assert!(!restored.options.home().contains("<canvas"));
        assert_eq!(
            restored.resolve("example.org").unwrap().host_str(),
            Some("example.org")
        );
        fs::remove_file(dir.join("settings.txt")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
