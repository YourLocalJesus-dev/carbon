//! The same catalog drives both native menus. Only the selected expression
//! is evaluated. Filter text is always encoded as data, never JavaScript.
use std::sync::LazyLock;

pub struct Report {
    pub group: &'static str,
    pub name: &'static str,
    expression: &'static str,
}

pub static ALL: LazyLock<Vec<Report>> = LazyLock::new(|| {
    include_str!("reports.txt")
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut parts = line.splitn(3, '|');
            Report {
                group: parts.next().unwrap(),
                name: parts.next().expect("missing report label"),
                expression: parts.next().expect("missing report expression"),
            }
        })
        .collect()
});

impl Report {
    pub fn script(&self, filter: &str) -> String {
        let filter = url::form_urlencoded::byte_serialize(filter.as_bytes())
            .collect::<String>()
            .replace('+', "%20");
        format!(
            "{}('{} / {}',decodeURIComponent('{}'))",
            include_str!("report.js").replace("/*REPORT*/", self.expression),
            self.group,
            self.name,
            filter
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_is_unique_and_filter_is_data() {
        let mut names = std::collections::HashSet::new();
        let mut groups = Vec::new();
        for item in ALL.iter() {
            assert!(names.insert((item.group, item.name)));
            if groups.last() != Some(&item.group) {
                assert!(!groups.contains(&item.group));
                groups.push(item.group);
            }
            assert!(!item.name.contains(['\'', '&', '\n']));
            assert!(!item.group.contains(['\'', '&', '\n']));
            let s = item.script("');unexpected(1);// + %");
            assert!(!s.contains("');unexpected"));
            assert!(s.contains("%2B%20%25"));
            assert!(!s.contains("/*REPORT*/"));
        }
        assert!(names.len() >= 100);
    }
}
