//! Native preferences and bookmark rows, built only on invalidation.
use super::{Browser, Origin, Row};
use crate::bookmarks::{Bookmarks, Item, Place, Root};
use crate::browser::{bookmark_bar::Choice, main_menu::SEARCH_ENGINES};

#[derive(Clone)]
pub(super) enum Action {
    Menu(Choice),
    Renderer,
    Sleep,
    Search,
}

impl Browser {
    pub(super) fn apply_option(&mut self, action: Action) {
        match action {
            Action::Menu(choice) => self.choose(choice, false),
            Action::Search => {
                let rows = self.search_rows();
                let x = f64::from(self.cursor.x);
                let y = f64::from(self.cursor.y);
                self.open_menu(
                    rows,
                    vello_cpu::kurbo::Rect::new(x, y, x + 1., y + 1.),
                    false,
                );
            }
            Action::Renderer | Action::Sleep => {
                if matches!(action, Action::Renderer) {
                    self.settings.prefer_servo = !self.settings.prefer_servo;
                } else {
                    self.settings.sleep_after_minutes = match self.settings.sleep_after_minutes {
                        None => Some(1.0),
                        Some(1.0) => Some(5.0),
                        Some(5.0) => Some(15.0),
                        Some(15.0) => Some(0.0),
                        _ => None,
                    };
                }
                self.tabs.apply_preferences(&self.settings);
                self.save_settings();
            }
        }
        self.invalidate_preferences();
        self.update_library();
    }

    pub(super) fn options(&self, query: &str, offset: usize, limit: usize) -> Vec<Row> {
        let mut rows = Vec::new();
        let query = query.to_lowercase();
        let mut add = |title: &str, detail: &str, value: &str, action: Action| {
            if query.is_empty()
                || [title, detail, value]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&query))
            {
                rows.push(Row {
                    title: title.into(),
                    detail: detail.into(),
                    source: Origin::Setting(value.into(), action),
                });
            }
        };
        let search = SEARCH_ENGINES
            .iter()
            .find(|(_, url)| *url == self.settings.search.as_deref())
            .map_or("Custom", |(label, _)| *label);
        add(
            "Search engine",
            "Used when you search from the address bar",
            search,
            Action::Search,
        );
        let system = if cfg!(windows) { "WebView2" } else { "WebKit" };
        add(
            "Default web engine",
            "New navigations · Servo is experimental. Switch a tab with Ctrl+Shift+E.",
            if self.settings.prefer_servo {
                "Servo"
            } else {
                system
            },
            Action::Renderer,
        );
        let sleep = match self.settings.sleep_after_minutes {
            None => "Automatic".to_string(),
            Some(0.0) => "Never".into(),
            Some(m) => format!("{m} min"),
        };
        add(
            "Background tabs",
            "Cycle through automatic, 1, 5, 15 minutes and never. Released pages reload.",
            &sleep,
            Action::Sleep,
        );
        let on = |v| if v { "On" } else { "Off" };
        if self.session.is_some() {
            add(
                "Restore tabs at startup",
                "Open the tabs from your last session",
                on(self.settings.reopen_tabs),
                Action::Menu(Choice::ToggleReopening),
            );
            add(
                "Keep browsing history",
                "Save visited pages in this profile",
                on(self.keeps_history()),
                Action::Menu(Choice::ToggleHistory),
            );
        }
        add(
            "Vertical tabs",
            "Move the tab strip to the side",
            on(self.settings.vertical_tabs),
            Action::Menu(Choice::ToggleVerticalTabs),
        );
        if let Some(b) = &self.bookmarks {
            add(
                "Bookmarks bar",
                "Show saved pages below the address bar",
                on(b.shows_bar()),
                Action::Menu(Choice::ToggleBar),
            );
        }
        add(
            "Tab order",
            "Use tab order instead of recent use for Ctrl+Tab",
            on(self.settings.tabs_in_order),
            Action::Menu(Choice::ToggleTabOrder),
        );
        add(
            "Ad and tracker blocking",
            if cfg!(windows) {
                "Applies to Servo tabs on Windows"
            } else {
                "Filter requests using the built-in lists"
            },
            on(self.ad_blocker.is_on()),
            Action::Menu(Choice::ToggleAdBlocking),
        );
        add(
            "Block pop-ups",
            "Block unrequested pop-ups in Servo",
            on(self.tabs.blocks_pop_ups.get()),
            Action::Menu(Choice::TogglePopUpBlocking),
        );
        rows.into_iter().skip(offset).take(limit).collect()
    }
}

// Walk both trees without copying icons or flattening the entire profile.
pub(super) fn saved(b: &Bookmarks, query: &str, mut skip: usize, limit: usize) -> Vec<Row> {
    struct Results {
        query: String,
        rows: Vec<Row>,
        limit: usize,
    }
    impl Results {
        fn walk(&mut self, items: &[Item], parent: &Place, folder: &str, skip: &mut usize) {
            let folder_match = self.query.is_empty() || folder.to_lowercase().contains(&self.query);
            for (i, item) in items.iter().enumerate() {
                if self.rows.len() == self.limit {
                    break;
                }
                match item {
                    Item::Folder { title, items } => self.walk(
                        items,
                        &parent.child(i),
                        &format!("{folder} / {title}"),
                        skip,
                    ),
                    Item::Page { title, url, .. } => {
                        if !folder_match
                            && !title.to_lowercase().contains(&self.query)
                            && !url.to_lowercase().contains(&self.query)
                        {
                            continue;
                        }
                        if *skip > 0 {
                            *skip -= 1;
                            continue;
                        }
                        self.rows.push(Row {
                            title: if title.is_empty() {
                                url.clone()
                            } else {
                                title.clone()
                            },
                            detail: format!("{folder}   ·   {url}"),
                            source: Origin::Bookmark(parent.child(i)),
                        });
                    }
                }
            }
        }
    }
    let mut result = Results {
        query: query.to_lowercase(),
        rows: vec![],
        limit,
    };
    for (root, label) in [
        (Root::Bar, "Bookmarks bar"),
        (Root::Other, "Other bookmarks"),
    ] {
        let place = Place::root(root);
        result.walk(
            b.items(&place).unwrap_or_default(),
            &place,
            label,
            &mut skip,
        );
    }
    result.rows
}
