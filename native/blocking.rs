// Ads and trackers in the system's WebKit. It compiles the filter lists once and keeps the result,
// and then checks requests in its own processes.
use super::content_rules::{VERSION, convert};
use super::wake;
use sanderling::ad_block::{AdBlocker, YOUTUBE, lists::Folders};
use std::cell::RefCell;
use std::sync::{Arc, Mutex, PoisonError};
use url::Url;

pub(super) use os::Filter;

/// What the names of the compiled lists begin with. The rest is where the lists come from.
const NAME: &str = "carbon-";
/// How many lists `convert` makes: two to block with and two to hide with.
const PARTS: usize = 4;

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// Nothing has asked for them yet.
    Idle,
    /// Pages wait for this, which takes some milliseconds.
    LookingUp,
    /// After an update of the lists. It takes some seconds, for which no page waits.
    Compiling,
    Ready,
    Failed,
}

struct Blocking {
    blocker: Arc<AdBlocker>,
    folders: Folders,
    state: State,
    name: String,
    /// The compiled lists as they come in.
    found: Vec<Option<Filter>>,
    left: usize,
    converted: Arc<Mutex<Option<Vec<String>>>>,
}

thread_local! {
    static BLOCKING: RefCell<Option<Blocking>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut Blocking) -> T) -> Option<T> {
    BLOCKING.with_borrow_mut(|blocking| blocking.as_mut().map(act))
}

pub(super) fn set_up(blocker: Arc<AdBlocker>, folders: Folders) {
    BLOCKING.set(Some(Blocking {
        blocker,
        folders,
        state: State::Idle,
        name: String::new(),
        found: Vec::new(),
        left: 0,
        converted: Arc::default(),
    }));
}

/// Gets the lists, unless that has been done or nobody wants them.
pub(super) fn start() {
    let name = with(|blocking| {
        if blocking.state != State::Idle || !blocking.blocker.is_on() {
            return None;
        }
        blocking.name = format!("{NAME}{VERSION}-{}", blocking.folders.stamp());
        blocking.expect(State::LookingUp);
        Some(blocking.name.clone())
    });
    let Some(name) = name.flatten() else { return };
    for part in 0..PARTS {
        os::look_up(&format!("{name}-{part}"), move |filter| found(part, filter));
    }
}

impl Blocking {
    fn expect(&mut self, state: State) {
        self.state = state;
        self.left = PARTS;
        self.found = vec![None; PARTS];
    }
}

fn found(part: usize, filter: Option<Filter>) {
    let state = with(|blocking| {
        blocking.found[part] = filter;
        blocking.left -= 1;
        if blocking.left > 0 {
            return None;
        }
        let has_all = blocking.found.iter().all(Option::is_some);
        blocking.state = match blocking.state {
            _ if has_all => State::Ready,
            State::LookingUp => State::Compiling,
            _ => State::Failed,
        };
        Some((blocking.state, blocking.name.clone()))
    });
    match state.flatten() {
        Some((State::Compiling, _)) => convert_lists(),
        Some((State::Ready, name)) => {
            os::remove_others(NAME, move |other| !other.starts_with(&name));
        }
        Some(_) => eprintln!("Carbon web view: the filter lists could not be compiled"),
        None => return,
    }
    super::page::blocking_changed();
}

fn convert_lists() {
    let Some((folders, converted)) =
        with(|blocking| (blocking.folders.clone(), blocking.converted.clone()))
    else {
        return;
    };
    let waker = super::waker();
    let thread = std::thread::Builder::new().name("Filter lists".into()).spawn(move || {
        let lists = std::panic::catch_unwind(|| convert(&folders.texts())).unwrap_or_default();
        *converted.lock().unwrap_or_else(PoisonError::into_inner) = Some(lists);
        if let Some(waker) = waker {
            waker.wake();
        }
    });
    if thread.is_err() {
        with(|blocking| blocking.state = State::Failed);
    }
}

/// Compiles the lists once they have been converted. To be called now and then.
pub(super) fn poll() {
    let lists = with(|blocking| {
        if blocking.state != State::Compiling {
            return None;
        }
        let lists = blocking.converted.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        if lists.len() == PARTS {
            blocking.expect(State::Compiling);
        } else {
            eprintln!("Carbon web view: there are no filter lists, so ads are not blocked");
            blocking.state = State::Failed;
        }
        Some((lists, blocking.name.clone()))
    });
    let Some((lists, name)) = lists.flatten() else { return };
    if lists.len() == PARTS {
        for (part, list) in lists.into_iter().enumerate() {
            os::compile(&format!("{name}-{part}"), list, move |filter| found(part, filter));
        }
    }
    wake();
}

pub(super) fn holds_pages() -> bool {
    with(|blocking| blocking.state == State::LookingUp).unwrap_or_default()
}

/// What to use on a page. None if the user wants its ads.
pub(super) fn filters(url: &Url) -> Option<Vec<Filter>> {
    with(|blocking| {
        let is_wanted = blocking.blocker.is_on() && !blocking.blocker.is_allowed_by_user(url);
        is_wanted.then(|| match blocking.state {
            State::Ready => blocking.found.iter().flatten().cloned().collect(),
            _ => Vec::new(),
        })
    })
    .flatten()
}

/// What the shield says about pages while blocking is on.
pub(super) fn status() -> &'static str {
    match with(|blocking| blocking.state) {
        Some(State::Ready) => "Ads and trackers are blocked on this page",
        Some(State::Failed) | None => "Ads can't be blocked: the filter lists failed",
        Some(_) => "Getting the filter lists ready, once",
    }
}

/// Jumps over the ads in YouTube's videos, which come from the site itself.
pub(super) fn script() -> String {
    format!(
        "(() => {{
    if (!/(^|\\.)youtube(-nocookie)?\\.com$/.test(location.hostname)) return;
    try {{
        const sheet = new CSSStyleSheet();
        sheet.replaceSync(\".ad-showing video {{ opacity: 0 !important }}\");
        document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    }} catch {{}}
    ({})();
}})();",
        YOUTUBE.trim_end()
    )
}

#[cfg(target_os = "linux")]
mod os {
    use gtk::{gio, glib};
    use std::ffi::{CStr, CString};
    use std::ptr::null_mut;
    use std::rc::Rc;
    use webkit2gtk::ffi as webkit;

    /// The bindings leave this one out.
    struct Owned(*mut webkit::WebKitUserContentFilter);

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: this is the reference that came with it.
            unsafe { webkit::webkit_user_content_filter_unref(self.0) };
        }
    }

    #[derive(Clone)]
    pub(crate) struct Filter(Rc<Owned>);

    impl Filter {
        pub(crate) fn as_ptr(&self) -> *mut webkit::WebKitUserContentFilter {
            self.0.0
        }
    }

    type Store = *mut webkit::WebKitUserContentFilterStore;
    type Finish = unsafe extern "C" fn(
        Store,
        *mut gio::ffi::GAsyncResult,
        *mut *mut glib::ffi::GError,
    ) -> *mut webkit::WebKitUserContentFilter;

    struct Call {
        finish: Finish,
        then: Box<dyn FnOnce(Option<Filter>)>,
    }

    unsafe extern "C" fn finished(
        store: *mut glib::gobject_ffi::GObject,
        result: *mut gio::ffi::GAsyncResult,
        call: glib::ffi::gpointer,
    ) {
        // SAFETY: `begin` has made the call, and WebKit answers each once, on this thread.
        let (call, filter) = unsafe {
            let call = Box::from_raw(call.cast::<Call>());
            let filter = (call.finish)(store.cast(), result, null_mut());
            (call, filter)
        };
        (call.then)((!filter.is_null()).then(|| Filter(Rc::new(Owned(filter)))));
    }

    fn store() -> Option<Store> {
        thread_local! {
            // Kept for as long as the program runs.
            static STORE: Option<Store> = {
                let folder = crate::browser::data_folder().ok()?.join("Filters");
                std::fs::create_dir_all(&folder).ok()?;
                let folder = CString::new(folder.to_str()?).ok()?;
                // SAFETY: it copies the text.
                Some(unsafe { webkit::webkit_user_content_filter_store_new(folder.as_ptr()) })
            };
        }
        STORE.with(|store| *store)
    }

    pub(super) fn look_up(name: &str, then: impl FnOnce(Option<Filter>) + 'static) {
        let (Some(store), Ok(name)) = (store(), CString::new(name)) else { return later(then) };
        let finish = webkit::webkit_user_content_filter_store_load_finish;
        let call = Box::into_raw(Box::new(Call { finish, then: Box::new(then) }));
        // SAFETY: `finished` takes the call back.
        unsafe {
            webkit::webkit_user_content_filter_store_load(
                store, name.as_ptr(), null_mut(), Some(finished), call.cast(),
            );
        }
    }

    pub(super) fn compile(name: &str, list: String, then: impl FnOnce(Option<Filter>) + 'static) {
        use glib::translate::ToGlibPtr;
        let (Some(store), Ok(name)) = (store(), CString::new(name)) else { return later(then) };
        let finish = webkit::webkit_user_content_filter_store_save_finish;
        let call = Box::into_raw(Box::new(Call { finish, then: Box::new(then) }));
        let list = glib::Bytes::from_owned(list.into_bytes());
        // SAFETY: as above. WebKit keeps a reference to the list.
        unsafe {
            webkit::webkit_user_content_filter_store_save(
                store, name.as_ptr(), list.to_glib_none().0, null_mut(), Some(finished), call.cast(),
            );
        }
    }

    /// The caller is not ready for an answer yet.
    fn later(then: impl FnOnce(Option<Filter>) + 'static) {
        glib::idle_add_local_once(move || then(None));
    }

    type Unwanted = Box<dyn Fn(&str) -> bool>;

    /// Removes what was compiled from older lists.
    pub(super) fn remove_others(start: &'static str, is_other: impl Fn(&str) -> bool + 'static) {
        unsafe extern "C" fn listed(
            store: *mut glib::gobject_ffi::GObject,
            result: *mut gio::ffi::GAsyncResult,
            unwanted: glib::ffi::gpointer,
        ) {
            // SAFETY: the list ends with null, and all of it is ours.
            unsafe {
                let unwanted = Box::from_raw(unwanted.cast::<Unwanted>());
                let names = webkit::webkit_user_content_filter_store_fetch_identifiers_finish(store.cast(), result);
                let mut next = names;
                while !next.is_null() && !(*next).is_null() {
                    if unwanted(&CStr::from_ptr(*next).to_string_lossy()) {
                        webkit::webkit_user_content_filter_store_remove(
                            store.cast(), *next, null_mut(), None, null_mut(),
                        );
                    }
                    next = next.add(1);
                }
                glib::ffi::g_strfreev(names);
            }
        }
        let Some(store) = store() else { return };
        let unwanted: Unwanted = Box::new(move |name| name.starts_with(start) && is_other(name));
        // SAFETY: `listed` takes the box back.
        unsafe {
            webkit::webkit_user_content_filter_store_fetch_identifiers(
                store, null_mut(), Some(listed), Box::into_raw(Box::new(unwanted)).cast(),
            );
        }
    }
}

#[cfg(target_os = "macos")]
mod os {
    use block2::RcBlock;
    use objc2_06::rc::Retained;
    use objc2_foundation_03::{NSArray, NSError, NSString};
    use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};
    use std::cell::Cell;

    pub(crate) type Filter = Retained<WKContentRuleList>;

    fn store() -> Option<Retained<WKContentRuleListStore>> {
        // SAFETY: on the main thread, as the marker says.
        unsafe { WKContentRuleListStore::defaultStore(objc2_06::MainThreadMarker::new()?) }
    }

    fn answer(
        then: impl FnOnce(Option<Filter>) + 'static,
    ) -> RcBlock<dyn Fn(*mut WKContentRuleList, *mut NSError)> {
        let then = Cell::new(Some(then));
        RcBlock::new(move |filter: *mut WKContentRuleList, error: *mut NSError| {
            // SAFETY: both are null or live through the call.
            let (filter, error) = unsafe { (Retained::retain(filter), error.as_ref()) };
            // Code 7 says that there is no such list yet.
            if let Some(error) = error.filter(|error| error.code() != 7) {
                eprintln!("Carbon web view: filter lists: {error}");
            }
            if let Some(then) = then.take() {
                then(filter);
            }
        })
    }

    pub(super) fn look_up(name: &str, then: impl FnOnce(Option<Filter>) + 'static) {
        let Some(store) = store() else { return };
        // SAFETY: WebKit answers on the main thread, later.
        unsafe {
            store.lookUpContentRuleListForIdentifier_completionHandler(
                Some(&NSString::from_str(name)), Some(&answer(then)),
            );
        }
    }

    pub(super) fn compile(name: &str, list: String, then: impl FnOnce(Option<Filter>) + 'static) {
        let Some(store) = store() else { return };
        // SAFETY: as above.
        unsafe {
            store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&NSString::from_str(name)), Some(&NSString::from_str(&list)), Some(&answer(then)),
            );
        }
    }

    /// Removes what was compiled from older lists.
    pub(super) fn remove_others(start: &'static str, is_other: impl Fn(&str) -> bool + 'static) {
        let Some(store) = store() else { return };
        let all = store.clone();
        let listed = RcBlock::new(move |names: *mut NSArray<NSString>| {
            // SAFETY: null or an array that lives through the call.
            let Some(names) = (unsafe { names.as_ref() }) else { return };
            for name in names {
                let text = name.to_string();
                if text.starts_with(start) && is_other(&text) {
                    let ignore = RcBlock::new(|_: *mut NSError| {});
                    // SAFETY: as above.
                    unsafe {
                        all.removeContentRuleListForIdentifier_completionHandler(Some(&name), Some(&ignore));
                    }
                }
            }
        });
        // SAFETY: as above.
        unsafe { store.getAvailableContentRuleListIdentifiers(Some(&listed)) };
    }
}
