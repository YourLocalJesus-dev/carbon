use scraper::{Html, Selector};
use std::{
    io::{self, Write},
    process::Command,
};
use url::Url;

fn address(input: &str) -> Result<Url, String> {
    let raw = if input.contains("://") {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    let u = Url::parse(&raw).map_err(|e| e.to_string())?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some()
    {
        return Err("Only HTTP(S) addresses without credentials are supported".into());
    }
    Ok(u)
}

fn clean(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .collect()
}

struct Page {
    url: Url,
    text: String,
    links: Vec<Url>,
}

fn parse(url: Url, html: &str) -> Page {
    let doc = Html::parse_document(html);
    let base = doc
        .select(&Selector::parse("base[href]").unwrap())
        .next()
        .and_then(|el| url.join(el.attr("href")?).ok())
        .unwrap_or_else(|| url.clone());
    let mut lines = Vec::new();
    let mut links = Vec::new();
    for el in doc.select(&Selector::parse("title,h1,h2,h3,p,li,pre,blockquote,a[href]").unwrap()) {
        let label = clean(&el.text().collect::<Vec<_>>().join(" "));
        if el.value().name() == "a" {
            if let Some(dest) = el
                .attr("href")
                .and_then(|s| base.join(s).ok())
                .and_then(|u| address(u.as_str()).ok())
            {
                lines.push(format!("[{}] {}  {}", links.len() + 1, label, dest));
                links.push(dest);
            }
        } else if !label.is_empty() {
            lines.push(label);
        }
    }
    Page {
        url,
        text: lines.join("\n"),
        links,
    }
}

fn load(url: &Url) -> Result<Page, String> {
    let result = Command::new("curl.exe")
        .args([
            "-q",
            "-fsSL",
            "--globoff",
            "--proto",
            "=http,https",
            "--max-redirs",
            "8",
            "--max-time",
            "20",
            "--max-filesize",
            "2097152",
            "--write-out",
            "\n%{url_effective}",
            "--",
            url.as_str(),
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(clean(&String::from_utf8_lossy(&result.stderr)));
    }
    let output = String::from_utf8_lossy(&result.stdout);
    let (body, final_url) = output.rsplit_once('\n').ok_or("Missing response URL")?;
    Ok(parse(address(final_url)?, body))
}

#[derive(Default)]
struct History {
    entries: Vec<Url>,
    current: usize,
}
impl History {
    fn visit(&mut self, url: Url) {
        self.entries.truncate(self.current + 1);
        self.entries.push(url);
        self.current = self.entries.len() - 1;
    }
}

fn main() {
    let mut history = History::default();
    let mut page: Option<Page> = None;
    let mut first = std::env::args().nth(1);
    println!("Carbon | enter a URL, link number, back, forward, reload or quit");
    loop {
        let mut input = String::new();
        if let Some(arg) = first.take() {
            input = arg
        } else {
            print!("carbon> ");
            if io::stdout().flush().is_err()
                || !matches!(io::stdin().read_line(&mut input), Ok(1..))
            {
                break;
            }
        }
        let s = input.trim();
        let index = match s {
            "quit" | "q" => break,
            "" => continue,
            "back" => Some(history.current.saturating_sub(1)),
            "forward" => Some(history.current + 1),
            "reload" => Some(history.current),
            _ => None,
        };
        if s == "back" && history.current == 0 {
            println!("No previous page");
            continue;
        }
        let target = if let Some(i) = index {
            history.entries.get(i).cloned().ok_or("No such page".into())
        } else if let Ok(n) = s.parse::<usize>() {
            page.as_ref()
                .and_then(|p| p.links.get(n.checked_sub(1)?))
                .cloned()
                .ok_or("No such link".into())
        } else {
            address(s)
        };
        match target.and_then(|u| load(&u)) {
            Ok(p) => {
                if let Some(i) = index {
                    history.current = i;
                    history.entries[i] = p.url.clone()
                } else {
                    history.visit(p.url.clone())
                }
                println!("\n{}\n{}\n", p.url, p.text);
                page = Some(p);
            }
            Err(e) => eprintln!("Navigation failed: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_urls() {
        assert_eq!(address("example.org").unwrap().scheme(), "https");
        for bad in ["file:///foo", "ftp://host", "https://user:pass@host"] {
            assert!(address(bad).is_err())
        }
    }
    #[test]
    fn resolve_links() {
        let p = parse(
            address("example.org").unwrap(),
            "<base href='/docs/'><p>Hello &amp; welcome</p><a href='one'>Go</a><a href='javascript:void(0)'>Skip</a>",
        );
        assert!(p.text.contains("Hello & welcome"));
        assert_eq!(p.links, vec![address("example.org/docs/one").unwrap()]);
    }
    #[test]
    fn branch_history() {
        let mut h = History::default();
        for path in ["a", "b", "c"] {
            h.visit(address(path).unwrap())
        }
        h.current = 1;
        h.visit(address("d").unwrap());
        assert_eq!(h.entries.len(), 3);
        assert_eq!(h.entries[2].host_str(), Some("d"));
    }
}
