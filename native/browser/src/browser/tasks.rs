//! A modeless Windows task manager. Its timer and process queries live on
//! its own thread; only the browser thread can activate or close a tab.
mod counters;
mod window;

use super::{Browser, EventLoopWaker};
use crate::tabs::TabId;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

pub(super) const ADDRESS: &str = "carbon://task-manager";

pub(super) fn is_address(url: &url::Url) -> bool {
    url.as_str()
        .trim_end_matches('/')
        .eq_ignore_ascii_case(ADDRESS)
}

type Tabs = Vec<(TabId, String)>;
enum Request {
    Refresh,
    Activate(TabId),
    Close(TabId),
}
enum Update {
    Tabs(Tabs),
    Raise,
}

pub(super) struct Manager {
    requests: Receiver<Request>,
    updates: Sender<Update>,
}

impl Browser {
    pub(super) fn open_tasks(&mut self) {
        self.close_popup();
        if let Some(manager) = &self.tasks
            && manager.updates.send(Update::Raise).is_ok()
        {
            return;
        }
        let (send, requests) = mpsc::channel();
        let (updates, recv) = mpsc::channel();
        let waker = self.waker.clone();
        let scale = self.window.scale_factor();
        let initial = self.tabs.task_rows();
        let thread = std::thread::Builder::new()
            .name("Task manager".into())
            .spawn(move || {
                window::run(scale, initial, recv, |request| {
                    let sent = send.send(request).is_ok();
                    waker.wake();
                    sent
                });
            });
        if thread.is_ok() {
            self.tasks = Some(Manager { requests, updates });
        }
    }

    pub(super) fn update_tasks(&mut self) {
        let Some(manager) = &self.tasks else { return };
        loop {
            match manager.requests.try_recv() {
                Ok(Request::Refresh) => {
                    let _ = manager.updates.send(Update::Tabs(self.tabs.task_rows()));
                }
                Ok(Request::Activate(id)) => {
                    if let Some(index) = self.tabs.index_of(id) {
                        self.tabs.activate(index);
                        self.window.set_minimized(false);
                        self.window.focus_window();
                    }
                }
                Ok(Request::Close(id)) => {
                    if let Some(index) = self.tabs.index_of(id) {
                        self.tabs.close(index);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.tasks = None;
                    break;
                }
            }
        }
    }
}
