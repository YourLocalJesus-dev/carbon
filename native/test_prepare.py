"""Run after python native/prepare.py. No compiler or network access required."""
import tempfile
import unittest
from pathlib import Path

import prepare


def read(name):
    return (prepare.SOURCE / name).read_text("utf8")


class PreparedBrowser(unittest.TestCase):
    def test_first_paint(self):
        browser = read("src/browser.rs")
        reveal = browser.split("fn reveal(", 1)[1].split("fn measurement(", 1)[0]
        self.assertLess(reveal.index("self.draw()"), reveal.index("set_visible(true)"))
        self.assertEqual(browser.count("window.reveal(&self.options)"), 2)
        tabs = read("src/tabs.rs")
        self.assertIn("active && self.content_started.get()", tabs)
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
        self.assertIn('ENABLED.with(Cell::get) && matches!(url.scheme(), "http" | "https")', tabs)
        self.assertIn('Tabs::enable_webview(!options.is_hidden())', read("src/browser.rs"))
        self.assertIn("options.SetIsInPrivateModeEnabled(true)?", tabs)
        self.assertIn("p.load_url(&url)", tabs)
        self.assertIn("!active || self.conserve.get()", tabs)
        self.assertIn('self.tabs.fit_compat(', read("src/browser.rs"))
        self.assertIn('("e", _) if modifiers == command_shift => self.tabs.switch_engine()', read("src/browser.rs"))
        self.assertIn('name = "webview2-com"', read("Cargo.lock"))
        self.assertNotIn("remote-debugging-port", tabs)

    def test_revision(self):
        self.assertEqual(prepare.git("rev-parse", "HEAD").decode().strip(), prepare.REV)

    def test_identity(self):
        self.assertIn('default-run = "carbon-native"', read("Cargo.toml"))
        self.assertIn('"Carbon Native"', read("src/lib.rs"))
        self.assertIn('CarbonNative/', read("src/identity.rs"))
        self.assertIn('folder.join("carbon-native")', read("src/browser.rs"))
        self.assertIn('fonts.line("Carbon"', read("src/start_page/mod.rs"))
        self.assertEqual((prepare.SOURCE / "packaging/carbon.ico").read_bytes(), prepare.icon())

    def test_external_destinations(self):
        self.assertNotIn('Updates::start(', read("src/browser.rs"))
        self.assertNotIn('sanderlingbrowser.com', read("src/browser/reporting.rs"))
        self.assertIn('Choose the recipient', read("src/browser/reporting.rs"))

    def test_svg_attribute_case(self):
        self.assertIn('get_attribute_string_value_with_namespace(&ns!(), &LocalName::from("preserveAspectRatio"))',
                      read(prepare.SVG))

    def test_background_tab_limits(self):
        tabs = read("src/tabs.rs")
        self.assertIn("SLEEP_AFTER: Duration = Duration::from_secs(5 * 60)", tabs)
        self.assertIn("!tab.is_lively", tabs)
        self.assertIn("field.value !== field.defaultValue", tabs)
        self.assertIn("!media.paused && !media.ended", tabs)

    def test_local_bundle(self):
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder)
            prepare.stage(output)
            for name in ["LICENSE", "engine/LICENSE", "js/LICENSE", "lists/README.txt"]:
                self.assertEqual((output / "notices" / name).read_bytes(),
                                 (prepare.SOURCE / name).read_bytes())
            for name in ["easylist.txt", "easyprivacy.txt"]:
                self.assertGreater((output / "lists" / name).stat().st_size, 1000)


if __name__ == "__main__":
    unittest.main()
