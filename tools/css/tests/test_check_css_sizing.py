import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from check_css_sizing import allow_key, violations


class Rules(unittest.TestCase):
    def ids(self, css):
        return [v[0] for v in violations(css)]

    def test_font_px(self):
        self.assertEqual(self.ids(".a { font-size: 12px }"), ["font-px"])

    def test_font_px_tiny(self):
        self.assertEqual(self.ids(".a { font-size: 9px }"), ["font-px", "font-tiny"])

    def test_root_px_ok(self):
        self.assertEqual(self.ids(":root { font-size: 16px }"), [])

    def test_font_viewport(self):
        self.assertEqual(self.ids(".a { font-size: clamp(1rem, 3.2vh, 2rem) }"), ["font-viewport"])

    def test_font_tiny_rem(self):
        self.assertEqual(self.ids(".a { font-size: 0.55rem }"), ["font-tiny"])

    def test_font_floor_ok(self):
        self.assertEqual(self.ids(".a { font-size: 0.6875rem }"), [])

    def test_icon_exempt(self):
        self.assertEqual(self.ids(".nav-menu-caret { font-size: 0.6em }"), [])

    def test_fixed_wide(self):
        self.assertEqual(self.ids(".a { width: 20.3125rem }"), ["fixed-wide"])

    def test_fixed_wide_px(self):
        self.assertEqual(self.ids(".a { min-width: 400px }"), ["fixed-wide"])

    def test_capped_ok(self):
        self.assertEqual(self.ids(".a { width: min(38.75rem, 92vw) }"), [])

    def test_small_ok(self):
        self.assertEqual(self.ids(".a { width: 5.25rem }"), [])

    def test_media(self):
        self.assertEqual(self.ids("@media (max-width: 53rem) { .a { color: red } }"), ["media-width"])

    def test_reduced_motion_ok(self):
        self.assertEqual(self.ids("@media (prefers-reduced-motion: reduce) { .a { color: red } }"), [])

    def test_container_query_ok(self):
        self.assertEqual(self.ids("@container bar (max-width: 50em) { .a { color: red } }"), [])

    def test_popover_vh(self):
        self.assertEqual(self.ids(".a { max-height: 60vh }"), ["popover-vh"])

    def test_min_vh_ok(self):
        self.assertEqual(self.ids(".a { max-height: min(60vh, 32em) }"), [])

    def test_exempt_comment(self):
        self.assertEqual(self.ids("/* sizing-ok: canvas */\n.a { font-size: 11px }"), [])

    def test_exempt_covers_one_rule(self):
        self.assertEqual(self.ids("/* sizing-ok: canvas */\n.a { font-size: 12px }\n.b { font-size: 12px }"), ["font-px"])

    def test_nested_in_at_rule(self):
        self.assertEqual(self.ids("@container (max-width: 40rem) { .a { font-size: 12px } }"), ["font-px"])

    def test_key_has_no_line(self):
        a = violations(".a { width: 20rem }")[0]
        b = violations("\n\n.x { color: red }\n.a { width: 20rem }")[0]
        self.assertEqual(allow_key("f.css", a), allow_key("f.css", b))


if __name__ == "__main__":
    unittest.main()
