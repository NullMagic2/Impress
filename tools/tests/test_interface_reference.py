"""Keep the native ribbon sizes consistent across generated pages."""
from pathlib import Path
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]


class ReferenceTests(unittest.TestCase):
    def test_matching_ribbon_controls_share_dimensions(self):
        xrc = ET.parse(ROOT / "crates/gui/ui/main.xrc")
        sizes = {n.get('name'): n.findtext('minsize') for n in xrc.iter('object')}
        numeric = ('font_size_combo', 'line_spacing_combo', 'indent_left_spin',
                   'indent_right_spin', 'spacing_before_spin', 'spacing_after_spin')
        self.assertEqual({sizes[n] for n in numeric}, {'96,28'})
        for group in [('font_color_button', 'highlight_button'),
                      ('typography_menu_button', 'hyphenation_button'),
                      ('markup_display_button', 'show_markup_button')]:
            self.assertEqual(len({sizes[n] for n in group}), 1, group)
