use std::{fs, io, path::PathBuf};
use url::Url;

// Never accept a path. Prefixing the directory also avoids Windows device names.
fn profile_folder(name: &str) -> io::Result<String> {
    if name.is_empty()
        || name.len() > 32
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Use 1–32 letters, digits, - or _ for CARBON_PROFILE.",
        ));
    }
    Ok(format!("profile-{}", name.to_ascii_lowercase()))
}

pub fn profile(root: PathBuf) -> io::Result<PathBuf> {
    match std::env::var_os("CARBON_PROFILE") {
        None => Ok(root),
        Some(name) => Ok(root
            .join("profiles")
            .join(profile_folder(name.to_str().unwrap_or(""))?)),
    }
}

#[cfg(test)]
pub fn destination(input: &str) -> Result<Url, &'static str> {
    resolve(input, "https://duckduckgo.com/")
}
pub fn resolve(input: &str, engine: &str) -> Result<Url, &'static str> {
    let text = input.trim();
    if text.is_empty() {
        return Err("Enter a website or some words to search for.");
    }
    let host = text.split(['/', '?', '#']).next().unwrap_or_default();
    let scheme = text.to_ascii_lowercase();
    let url = if scheme.starts_with("https://") || scheme.starts_with("http://") {
        Url::parse(text)
    } else if text.contains("://")
        || ["file:", "data:", "javascript:", "about:", "mailto:"]
            .iter()
            .any(|s| scheme.starts_with(s))
    {
        return Err("Carbon opens HTTP and HTTPS addresses only.");
    } else if !host.contains(char::is_whitespace)
        && (host.contains('.')
            || host.starts_with('[')
            || host
                .split(':')
                .next()
                .is_some_and(|h| h.eq_ignore_ascii_case("localhost")))
    {
        Url::parse(&format!("http://{text}")).and_then(|u| {
            if matches!(u.host(), Some(url::Host::Domain("localhost")))
                || matches!(u.host(), Some(url::Host::Ipv4(ip)) if ip.is_loopback())
                || matches!(u.host(), Some(url::Host::Ipv6(ip)) if ip.is_loopback())
            {
                Ok(u)
            } else {
                Url::parse(&format!("https://{text}"))
            }
        })
    } else {
        let mut url = Url::parse(engine).unwrap();
        url.query_pairs_mut().append_pair("q", text);
        return Ok(url);
    }
    .map_err(|_| "Check the website address and try again.")?;
    if !safe(&url) {
        return Err("Use an HTTP or HTTPS address without embedded credentials.");
    }
    Ok(url)
}

pub fn safe(u: &Url) -> bool {
    matches!(u.scheme(), "http" | "https") && u.username().is_empty() && u.password().is_none()
}

pub struct Library {
    path: PathBuf,
    pub items: Vec<Url>,
}
impl Library {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let text = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let items = text
            .lines()
            .filter_map(|s| Url::parse(s).ok())
            .filter(safe)
            .collect();
        Ok(Self { path, items })
    }
    fn store(&mut self, items: Vec<Url>) -> io::Result<()> {
        let temp = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        let mut data = String::new();
        for url in &items {
            data.push_str(url.as_str());
            data.push('\n');
        }
        fs::write(&temp, data)?;
        fs::rename(temp, &self.path)?;
        self.items = items;
        Ok(())
    }
    pub fn visit(&mut self, url: Url) -> io::Result<()> {
        if !safe(&url) || self.items.first() == Some(&url) {
            return Ok(());
        }
        let mut items = self.items.clone();
        items.insert(0, url);
        items.truncate(200);
        self.store(items)
    }
    pub fn toggle(&mut self, url: Url) -> io::Result<()> {
        if !safe(&url) {
            return Ok(());
        }
        let mut items = self.items.clone();
        if let Some(i) = items.iter().position(|u| u == &url) {
            items.remove(i);
        } else {
            items.insert(0, url);
        }
        self.store(items)
    }
    pub fn clear(&mut self) -> io::Result<()> {
        self.store(Vec::new())
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn separate_profiles() {
        for bad in ["", "../old", "C:/", "a.b", " work", "a:b"] {
            assert!(super::profile_folder(bad).is_err());
        }
        assert_eq!(super::profile_folder("Work").unwrap(), "profile-work");
        let root = std::env::temp_dir().join(format!("CarbonProfileTest-{}", std::process::id()));
        let work = root.join(super::profile_folder("work").unwrap());
        std::fs::create_dir_all(&work).unwrap();
        let path = work.join("history.txt");
        let mut visits = super::Library::open(path.clone()).unwrap();
        visits
            .visit(super::Url::parse("https://example.org/").unwrap())
            .unwrap();
        assert!(
            super::Library::open(root.join("history.txt"))
                .unwrap()
                .items
                .is_empty()
        );
        assert_eq!(super::Library::open(path.clone()).unwrap().items.len(), 1);
        visits.clear().unwrap();
        assert!(super::Library::open(path.clone()).unwrap().items.is_empty());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(work).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    use super::*;
    #[test]
    fn addresses() {
        assert_eq!(
            destination(" example.org/a b ").unwrap().as_str(),
            "https://example.org/a%20b"
        );
        assert_eq!(
            destination("http://localhost:9000").unwrap().scheme(),
            "http"
        );
        for bad in [
            "",
            "file:///c:/",
            "javascript:alert(1)",
            "https://me:secret@host",
            "https://[",
        ] {
            assert!(destination(bad).is_err());
        }
    }
    #[test]
    fn local_development_addresses() {
        assert_eq!(destination("localhost:443").unwrap().port(), Some(443));
        assert_eq!(destination("example.org:80").unwrap().port(), Some(80));
        for name in ["LOCALHOST:5173", "127.0.0.1:8000", "[::1]:8080"] {
            assert_eq!(destination(name).unwrap().scheme(), "http");
        }
        assert_eq!(
            destination("https://localhost:8443").unwrap().scheme(),
            "https"
        );
        assert_eq!(
            destination("localhost.example.org").unwrap().scheme(),
            "https"
        );
    }
    #[test]
    fn query() {
        let u = destination("rust & C++ #1").unwrap();
        assert_eq!(u.query_pairs().next().unwrap().1, "rust & C++ #1");
    }
    #[test]
    fn recent_visits_survive_restart() {
        let path = std::env::temp_dir().join(format!("carbon-visits-{}.txt", std::process::id()));
        let mut history = Library::open(path.clone()).unwrap();
        history.items = (0..200)
            .map(|n| destination(&format!("example.org/{n}")).unwrap())
            .collect();
        history.visit(Url::parse("about:blank").unwrap()).unwrap();
        history.visit(destination("example.com").unwrap()).unwrap();
        let saved = Library::open(path.clone()).unwrap();
        assert_eq!(saved.items.len(), 200);
        assert_eq!(saved.items[0].host_str(), Some("example.com"));
        assert_eq!(saved.items[1].path(), "/0");
        assert_eq!(saved.items.last().unwrap().path(), "/198");
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn persistence() {
        let p = std::env::temp_dir().join(format!("carbon-test-{}.txt", std::process::id()));
        let mut lib = Library::open(p.clone()).unwrap();
        lib.clear().unwrap();
        let url = destination("example.org").unwrap();
        lib.toggle(url.clone()).unwrap();
        let mut lib = Library::open(p.clone()).unwrap();
        assert_eq!(lib.items, std::slice::from_ref(&url));
        lib.toggle(url.clone()).unwrap();
        assert!(lib.items.is_empty());
        lib.visit(url.clone()).unwrap();
        lib.visit(url).unwrap();
        assert_eq!(lib.items.len(), 1);
        lib.clear().unwrap();
        assert!(Library::open(p.clone()).unwrap().items.is_empty());
        fs::remove_file(p).unwrap();
    }
}
