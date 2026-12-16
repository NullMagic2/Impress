"""AT-SPI focus inspection for the X11 checks."""
import os
os.environ['GDK_BACKEND'] = 'x11'
import gi
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi

def focused_text():
    def walk(node):
        try:
            # Older ATK also marks a small parent window focused. Inspect
            # editable text nodes rather than stopping at that container.
            if node.get_role_name() == 'text' and node.get_state_set().contains(Atspi.StateType.FOCUSED):
                box = node.get_component_iface().get_extents(Atspi.CoordType.SCREEN)
                return node.get_role_name(), node.get_name(), box.width, box.height
            for child in range(node.get_child_count()):
                result = walk(node.get_child_at_index(child))
                if result:
                    return result
        except Exception:
            pass
    return walk(Atspi.get_desktop(0))
