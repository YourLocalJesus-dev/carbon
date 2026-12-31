"""Run after python native/prepare.py. No compiler or network access required."""
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

import prepare


def read(name):
    if name == "src/tabs.rs":
        return "\n".join((prepare.SOURCE / path).read_text("utf8") for path in
                         ("src/tabs.rs", "src/tabs/compat.rs", "src/tabs/compat/webview.rs",
                          "src/tabs/compat/webkit.rs", "src/tabs/compat/blocking.rs"))
    return (prepare.SOURCE / name).read_text("utf8")


class PreparedBrowser(unittest.TestCase):
    def test_first_paint(self):
        browser = read("src/browser.rs")
        reveal = browser.split("fn reveal(", 1)[1].split("fn measurement(", 1)[0]
        self.assertLess(reveal.index("self.draw()"), reveal.index("set_visible(true)"))
        self.assertEqual(browser.count("window.reveal(&self.options)"), 2)
        tabs = read("src/tabs.rs")
        self.assertIn("active && self.state.started.get()", tabs)
        self.assertIn("SetDefaultBackgroundColor", tabs)

    def test_servo_lists_start_before_page_creation(self):
        browser = read("src/browser.rs")
        self.assertIn("!options.is_hidden() && extensions.ids().is_empty()", browser)
        self.assertIn("lists::defer(&ad_blocker, &list_folders)", browser)
        prepare_view = read("src/tabs.rs").split("fn prepare(&self, builder:", 1)[1]
        self.assertLess(prepare_view.index("lists::activate"), prepare_view.index("builder.hidpi_scale_factor"))
        self.assertIn("pending_lists).take()", read("src/ad_block/lists.rs"))

    def test_webview_host(self):
        tabs = read("src/tabs.rs")
        self.assertIn('ENABLED.with(Cell::get) && is_web(url)', tabs)
        self.assertIn('Tabs::enable_webview(has_web, waker.clone_box())', read("src/browser.rs"))
        self.assertIn("options.SetIsInPrivateModeEnabled(true)?", tabs)
        self.assertIn("p.load_url(&url)", tabs)
        # The page that shows gets all the memory it wants, also YouTube.
        self.assertIn("let low = !active;", tabs)
        self.assertIn('self.tabs.fit_compat(', read("src/browser.rs"))
        self.assertIn('("e", _) if modifiers == command_shift => self.tabs.switch_engine()', read("src/browser.rs"))
        self.assertIn('name = "webview2-com"', read("Cargo.lock"))
        self.assertNotIn("remote-debugging-port", tabs)

    def test_every_system_has_a_web_view(self):
        tabs, browser = read("src/tabs.rs"), read("src/browser.rs")
        for part in ("mod shortcuts", "mod compat", "mod page"):
            self.assertIn(part, tabs)
        self.assertIn('wry = { version = "=0.58.2"', read("Cargo.toml"))
        self.assertIn('name = "webkit2gtk"', read("Cargo.lock"))
        # Private tabs must not reach the regular profile.
        self.assertIn("webkit2gtk::WebContext::new_ephemeral()", tabs)
        self.assertIn("builder.with_incognito(true)", tabs)
        self.assertIn(".filter(|_| !crate::private::is_private())", tabs)
        # Hidden pages rest, and a minimized window hides its page without a redraw.
        self.assertIn("self.rest_compat(now, sleep_after)", tabs)
        self.assertEqual(browser.count("self.fit_web();"), 2)

    def test_prepare_uses_only_local_sources(self):
        with patch("sys.argv", ["prepare.py"]), patch("subprocess.Popen") as process:
            prepare.main()
            process.assert_not_called()

    def test_local_sources(self):
        self.assertEqual(prepare.SOURCE, prepare.HERE / "browser")
        self.assertIn('name = "carbon"', read("Cargo.lock"))
        self.assertIn("MIT license", (prepare.ROOT / "docs/notices/SOURCE.txt").read_text("utf8"))
        self.assertIn("Copyright (c)", read("LICENSE"))
        self.assertFalse(any(line.strip() and not line.startswith("#")
                             for line in read("packaging/update-keys.txt").splitlines()))

    def test_identity(self):
        self.assertIn('default-run = "carbon-native"', read("Cargo.toml"))
        self.assertIn('"Carbon Native"', read("src/lib.rs"))
        self.assertIn('CarbonNative/', read("src/identity.rs"))
        self.assertIn('folder.join("carbon-native")', read("src/browser.rs"))
        self.assertIn('fonts.line("Carbon"', read("src/start_page/mod.rs"))
        self.assertTrue(prepare.icon().startswith(b"\x00\x00\x01\x00"))

    def test_external_destinations(self):
        self.assertNotIn('Updates::start(', read("src/browser.rs"))
        self.assertIn('const ADDRESS: &str = "";', read("src/browser/reporting.rs"))
        self.assertIn('Choose the recipient', read("src/browser/reporting.rs"))

    def test_svg_attribute_case(self):
        self.assertIn('get_attribute_string_value_with_namespace(&ns!(), &LocalName::from("preserveAspectRatio"))',
                      read(prepare.SVG))

    def test_mac_layers(self):
        surface = read(prepare.SURFMAN)
        self.assertEqual(surface.count(".setTransform("), 2)
        self.assertNotIn("setSublayerTransform", surface)

    def test_background_tab_limits(self):
        tabs = read("src/tabs.rs")
        self.assertIn("SLEEP_AFTER: Duration = Duration::from_secs(5 * 60)", tabs)
        self.assertIn("!tab.is_lively", tabs)
        self.assertIn("field.value !== field.defaultValue", tabs)
        self.assertIn("!media.paused && !media.ended", tabs)

    def test_web_downloads_and_filters(self):
        self.assertIn("fn begin_web(", read("src/downloads.rs"))
        browser = read("src/browser.rs")
        self.assertIn("compat::connect(", browser)
        self.assertIn("PageCommand::Dismiss", browser)
        # Both build systems and the packages take the version from one place.
        self.assertRegex(prepare.VERSION, r"^\d+\.\d+\.\d+(-[0-9a-z.]+)?$")
        self.assertIn("AppVersion={#Version}", (prepare.HERE / "installer.iss").read_text("utf8"))

    def test_local_bundle(self):
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder)
            prepare.stage(output)
            self.assertEqual((output / "notices/SOURCE.txt").read_bytes(),
                             (prepare.ROOT / "docs/notices/SOURCE.txt").read_bytes())
            self.assertEqual((output / "notices/Carbon-AGPL-3.0.txt").read_bytes(),
                             (prepare.ROOT / "LICENSE").read_bytes())
            for name in ["LICENSE", "engine/LICENSE", "js/LICENSE", "lists/README.txt"]:
                self.assertEqual((output / "notices" / name).read_bytes(),
                                 (prepare.SOURCE / name).read_bytes())
            for name in ["easylist.txt", "easyprivacy.txt"]:
                self.assertGreater((output / "lists" / name).stat().st_size, 1000)


if __name__ == "__main__":
    unittest.main()
