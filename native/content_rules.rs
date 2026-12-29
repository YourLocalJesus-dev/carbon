// Turns filter lists in the form of Adblock Plus into WebKit's content rules, which WebKit compiles
// once and then checks by itself, without asking the browser for each request.
// <https://developer.apple.com/documentation/safariservices/creating-a-content-blocker>
//
// A wrong rule makes WebKit refuse the whole list, so what is not surely right is left out.
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Changes when the same lists give other rules, so that they are compiled again.
pub(super) const VERSION: u32 = 1;
/// How many selectors one rule hides.
const SELECTORS: usize = 200;
/// What WebKit takes in one list is 150,000.
const MOST: usize = 140_000;

const TYPES: [(&str, &str); 11] = [
    ("script", "script"),
    ("image", "image"),
    ("stylesheet", "style-sheet"),
    ("font", "font"),
    ("media", "media"),
    ("xmlhttprequest", "fetch"),
    ("websocket", "websocket"),
    ("ping", "ping"),
    ("other", "other"),
    ("object", "other"),
    // Pages themselves are let through at the end of each list.
    ("subdocument", "document"),
];

#[derive(Default)]
struct Options<'a> {
    types: Vec<&'static str>,
    load: Option<&'static str>,
    domains: Vec<String>,
    except: Vec<String>,
    is_case_sensitive: bool,
    is_important: bool,
    /// Those that are about whole pages.
    page: Vec<&'a str>,
}

impl<'a> Options<'a> {
    /// None if there is something that WebKit cannot do.
    fn read(text: &'a str) -> Option<Self> {
        let mut options = Self::default();
        let (mut only, mut without) = (Vec::new(), Vec::new());
        for option in text.split(',') {
            let (is_not, name) = match option.strip_prefix('~') {
                Some(name) => (true, name),
                None => (false, option),
            };
            if let Some((_, kind)) = TYPES.iter().find(|(known, _)| *known == name) {
                if is_not { without.push(*kind) } else { only.push(*kind) }
                continue;
            }
            match name {
                "third-party" => {
                    options.load = Some(if is_not { "first-party" } else { "third-party" });
                }
                "match-case" => options.is_case_sensitive = true,
                "important" => options.is_important = true,
                // Windows that pages open need a click, and `~document` is what is meant anyway.
                "document" if is_not => {}
                "popup" | "document" | "elemhide" | "generichide" => options.page.push(name),
                _ => {
                    let domains = name.strip_prefix("domain=")?;
                    (options.domains, options.except) = domains_in(domains, '|')?;
                }
            }
        }
        if !without.is_empty() {
            only.extend(TYPES.iter().map(|(_, kind)| *kind).filter(|kind| !without.contains(kind)));
        }
        only.sort_unstable();
        only.dedup();
        options.types = only;
        Some(options)
    }

    fn trigger(&self, filter: String) -> Value {
        let mut trigger = json!({ "url-filter": filter });
        if !self.types.is_empty() {
            trigger["resource-type"] = json!(self.types);
        }
        if let Some(load) = self.load {
            trigger["load-type"] = json!([load]);
        }
        if self.is_case_sensitive {
            trigger["url-filter-is-case-sensitive"] = json!(true);
        }
        only_on(&mut trigger, &self.domains, &self.except);
        trigger
    }
}

fn only_on(trigger: &mut Value, domains: &[String], except: &[String]) {
    if !domains.is_empty() {
        trigger["if-domain"] = json!(domains);
    } else if !except.is_empty() {
        trigger["unless-domain"] = json!(except);
    }
}

/// Where a filter is for, and where it is not. WebKit takes only one of both.
fn domains_in(text: &str, separator: char) -> Option<(Vec<String>, Vec<String>)> {
    let (mut domains, mut except) = (Vec::new(), Vec::new());
    for domain in text.split(separator).filter(|domain| !domain.is_empty()) {
        let (list, domain) = match domain.strip_prefix('~') {
            Some(domain) => (&mut except, domain),
            None => (&mut domains, domain),
        };
        // Such as `google.*`, which WebKit does not know.
        if is_host(domain) {
            list.push(format!("*{}", domain.to_ascii_lowercase()));
        } else if !domain.ends_with(".*") {
            return None;
        } else if std::ptr::eq(list, &except) {
            return None;
        }
    }
    let is_usable = domains.is_empty() != except.is_empty();
    is_usable.then_some((domains, except))
}

fn is_host(text: &str) -> bool {
    let is_part = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_');
    !text.is_empty() && !text.starts_with('.') && !text.ends_with('.') && text.bytes().all(is_part)
}

/// The regular expression for an address. WebKit knows only the simplest ones.
fn pattern(filter: &str) -> Option<String> {
    let is_regex = filter.len() > 1 && filter.starts_with('/') && filter.ends_with('/');
    if is_regex || !filter.bytes().all(|byte| byte.is_ascii_graphic()) {
        return None;
    }
    let (mut regex, rest) = if let Some(rest) = filter.strip_prefix("||") {
        ("^[a-z]+://([^/:]*\\.)?".to_owned(), rest)
    } else if let Some(rest) = filter.strip_prefix('|') {
        ("^".to_owned(), rest)
    } else {
        (String::new(), filter)
    };
    let (rest, is_end) = rest.strip_suffix('|').map_or((rest, false), |rest| (rest, true));
    // They say nothing at the ends, where anything may follow.
    let rest = if is_end { rest } else { rest.trim_end_matches('*') };
    let rest = if regex.is_empty() { rest.trim_start_matches('*') } else { rest };
    // Too little to go by.
    if rest.len() < 3 {
        return None;
    }
    for character in rest.chars() {
        match character {
            '*' => regex.push_str(".*"),
            '^' => regex.push_str("[^a-z0-9_.%-]"),
            '|' => return None,
            '.' | '+' | '?' | '$' | '(' | ')' | '[' | ']' | '{' | '}' | '\\' => {
                regex.push('\\');
                regex.push(character);
            }
            _ => regex.push(character),
        }
    }
    if is_end {
        regex.push('$');
    }
    Some(regex)
}

fn rule(trigger: Value, kind: &str) -> Value {
    json!({ "trigger": trigger, "action": { "type": kind } })
}

fn hide(selector: String, domains: &[String], except: &[String]) -> Value {
    let mut trigger = json!({ "url-filter": ".*", "resource-type": ["document"] });
    only_on(&mut trigger, domains, except);
    json!({ "trigger": trigger, "action": { "type": "css-display-none", "selector": selector } })
}

/// One that is surely right, so that it can share a rule: a wrong one makes the others void.
fn is_simple(selector: &str) -> bool {
    let mut characters = selector.chars();
    matches!(characters.next(), Some('.' | '#'))
        && characters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|other| other.is_ascii_alphanumeric() || matches!(other, '-' | '_'))
}

/// What only extensions can do.
fn is_plain(selector: &str) -> bool {
    !selector.is_empty()
        && !["+js(", ":-abp-", ":style(", ":remove(", ":upward(", ":has-text(", ":matches-", ":xpath(", "{"]
            .iter()
            .any(|other| selector.contains(other))
}

#[derive(Default)]
struct Lists {
    block: Vec<Value>,
    allow: Vec<Value>,
    important: Vec<Value>,
    /// Pages on which nothing is blocked or hidden, nothing is hidden, and only what is meant for
    /// them is hidden.
    pages: Vec<Value>,
    no_hiding: Vec<Value>,
    no_generic_hiding: Vec<Value>,
}

impl Lists {
    fn read(&mut self, line: &str) {
        let (is_allowed, filter) = match line.strip_prefix("@@") {
            Some(filter) => (true, filter),
            None => (false, line),
        };
        let (address, options) = match filter.rsplit_once('$') {
            Some((address, options)) => (address, Options::read(options)),
            None => (filter, Some(Options::default())),
        };
        let Some(options) = options else { return };
        if !options.page.is_empty() {
            if is_allowed && let Some(regex) = pattern(address) {
                self.allow_page(regex, &options.page);
            }
            // The other kinds in the same filter still count.
            if options.types.is_empty() {
                return;
            }
        }
        // Everything on some sites.
        let regex = match address {
            "" | "*" if !options.domains.is_empty() => Some(".*".to_owned()),
            _ => pattern(address),
        };
        let Some(regex) = regex else { return };
        let trigger = options.trigger(regex);
        if is_allowed {
            self.allow.push(rule(trigger, "ignore-previous-rules"));
        } else if options.is_important {
            self.important.push(rule(trigger, "block"));
        } else {
            self.block.push(rule(trigger, "block"));
        }
    }

    fn allow_page(&mut self, regex: String, kinds: &[&str]) {
        let of_page = json!({ "url-filter": regex, "resource-type": ["document"] });
        if kinds.contains(&"document") {
            let everything = json!({ "url-filter": ".*", "if-top-url": [regex] });
            self.pages.push(rule(everything, "ignore-previous-rules"));
        }
        if kinds.contains(&"elemhide") {
            self.no_hiding.push(rule(of_page.clone(), "ignore-previous-rules"));
        }
        if kinds.contains(&"generichide") {
            self.no_generic_hiding.push(rule(of_page, "ignore-previous-rules"));
        }
    }
}

/// The selectors to hide, and by which sites.
#[derive(Default)]
struct Hiding<'a> {
    everywhere: Vec<&'a str>,
    /// By where they are and where they are not.
    some: BTreeMap<(Vec<String>, Vec<String>), Vec<&'a str>>,
    /// Where one that is for everywhere is not wanted.
    except: HashMap<&'a str, Vec<String>>,
}

impl<'a> Hiding<'a> {
    fn read(&mut self, sites: &'a str, selector: &'a str) {
        if !is_plain(selector) {
            return;
        }
        if sites.is_empty() {
            self.everywhere.push(selector);
        } else if let Some(sites) = domains_in(sites, ',') {
            self.some.entry(sites).or_default().push(selector);
        }
    }

    fn except(&mut self, sites: &str, selector: &'a str) {
        let domains = domains_in(sites, ',').map(|(domains, _)| domains);
        self.except.entry(selector).or_default().extend(domains.unwrap_or_default());
    }

    fn rules(&self, selectors: &[&str], domains: &[String], except: &[String]) -> Vec<Value> {
        let (simple, others): (Vec<&str>, Vec<&str>) =
            selectors.iter().partition(|selector| is_simple(selector));
        simple
            .chunks(SELECTORS)
            .map(|some| hide(some.join(","), domains, except))
            .chain(others.into_iter().map(|one| hide(one.to_owned(), domains, except)))
            .collect()
    }

    fn generic(&self) -> Vec<Value> {
        let (some, all): (Vec<&str>, Vec<&str>) =
            self.everywhere.iter().partition(|selector| self.except.contains_key(*selector));
        let mut rules = self.rules(&all, &[], &[]);
        for selector in some {
            // Without a site it is taken back altogether.
            if let Some(sites) = self.except.get(selector).filter(|sites| !sites.is_empty()) {
                rules.push(hide(selector.to_owned(), &[], sites));
            }
        }
        rules
    }

    fn specific(&self) -> Vec<Value> {
        let mut rules = Vec::new();
        for ((domains, except), selectors) in &self.some {
            let wanted = |selector: &&str| {
                let taken_back = self.except.get(selector);
                !taken_back.is_some_and(|sites| domains.iter().any(|site| sites.contains(site)))
            };
            let selectors: Vec<&str> = selectors.iter().copied().filter(wanted).collect();
            rules.extend(self.rules(&selectors, domains, except));
        }
        rules
    }
}

/// The lists for WebKit as JSON: what to block for each of the texts, then what to hide.
pub(super) fn convert(texts: &[String]) -> Vec<String> {
    let mut hiding = Hiding::default();
    let mut common = Lists::default();
    let mut blocks = Vec::new();
    let without_comments = |line: &&str| !line.is_empty() && !line.starts_with(['!', '[']);
    let removed: HashSet<&str> = texts
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(|line| line.strip_suffix("badfilter")?.strip_suffix([',', '$']))
        .collect();
    for text in texts {
        for line in text.lines().map(str::trim).filter(without_comments) {
            if let Some((sites, selector)) = line.split_once("#@#") {
                hiding.except(sites, selector);
            } else if let Some((sites, selector)) = line.split_once("##") {
                hiding.read(sites, selector);
            } else if !["#?#", "#$#", "#@?#", "#@$#", "#%#"].iter().any(|kind| line.contains(kind))
                && !removed.contains(line)
            {
                common.read(line);
            }
        }
        blocks.push(std::mem::take(&mut common.block));
    }
    // Whatever a list says, a page that somebody opens is never blocked.
    let pages = rule(
        json!({ "url-filter": ".*", "resource-type": ["document", "popup"], "load-context": ["top-frame"] }),
        "ignore-previous-rules",
    );
    let mut lists: Vec<Vec<Value>> = blocks
        .into_iter()
        .map(|mut block| {
            // Exceptions count within one list only, so each has all of them.
            let others = [&common.allow, &common.important, &common.pages];
            block.truncate(MOST - others.iter().map(|list| list.len()).sum::<usize>());
            block.extend(others.into_iter().flatten().cloned());
            block.push(pages.clone());
            block
        })
        .collect();
    let mut generic = hiding.generic();
    generic.extend(common.no_generic_hiding.iter().chain(&common.no_hiding).chain(&common.pages).cloned());
    let mut specific = hiding.specific();
    specific.extend(common.no_hiding.iter().chain(&common.pages).cloned());
    lists.extend([generic, specific]);
    lists.iter().map(|list| serde_json::to_string(list).unwrap_or_default()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(text: &str) -> Vec<Vec<Value>> {
        let lists = convert(&[text.to_owned()]);
        lists.iter().map(|list| serde_json::from_str(list).unwrap()).collect()
    }

    #[test]
    fn addresses() {
        assert_eq!(pattern("||ads.com^").unwrap(), r"^[a-z]+://([^/:]*\.)?ads\.com[^a-z0-9_.%-]");
        assert_eq!(pattern("/ad?x=*&b").unwrap(), r"/ad\?x=.*&b");
        assert_eq!(pattern("|https://a.b/|").unwrap(), r"^https://a\.b/$");
        for wrong in ["/ad(s|x)/", "ä.com/ad", "*", "a|b.com"] {
            assert_eq!(pattern(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn blocking() {
        let lists = converted(
            "! comment\n||a.com^$third-party,script\n/banner/*$domain=x.com|y.com\n||b.com^$csp=x\n\
             @@||a.com/fine^\n@@||good.com^$document\n||p.com^$popup\n||c.com^$~image,important",
        );
        let block = &lists[0];
        assert_eq!(block.len(), 6);
        assert_eq!(block[0]["trigger"]["load-type"], json!(["third-party"]));
        assert_eq!(block[0]["trigger"]["resource-type"], json!(["script"]));
        assert_eq!(block[1]["trigger"]["if-domain"], json!(["*x.com", "*y.com"]));
        assert_eq!(block[2]["action"]["type"], "ignore-previous-rules");
        // After the exceptions.
        assert_eq!(block[3]["action"]["type"], "block");
        assert!(!block[3]["trigger"]["resource-type"].as_array().unwrap().contains(&json!("image")));
        assert!(block[4]["trigger"]["if-top-url"].is_array());
        assert_eq!(block[5]["trigger"]["load-context"], json!(["top-frame"]));
    }

    #[test]
    fn hiding() {
        let lists = converted(
            "##.ad\n###banner\n##.kept\nx.com#@#.kept\n##div[id^=\"ad\"]\nx.com,y.com##.box\n\
             z.com#?#.a:-abp-has(b)\nz.com##+js(x)\n@@||n.com^$generichide",
        );
        let (generic, specific) = (&lists[1], &lists[2]);
        assert_eq!(generic[0]["action"]["selector"], ".ad,#banner");
        assert_eq!(generic[1]["action"]["selector"], "div[id^=\"ad\"]");
        assert_eq!(generic[2]["trigger"]["unless-domain"], json!(["*x.com"]));
        assert_eq!(generic[3]["action"]["type"], "ignore-previous-rules");
        assert_eq!(specific.len(), 1);
        assert_eq!(specific[0]["trigger"]["if-domain"], json!(["*x.com", "*y.com"]));
    }
}
