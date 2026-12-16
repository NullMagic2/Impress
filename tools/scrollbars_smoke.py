"""Check native document scrollbar visibility through a zoom round trip."""
from pathlib import Path
import os, subprocess, tempfile, time
from ui_support import click, exe, key, qa, screenshot, wait, wait_for_window
from ui_focus import Atspi


def horizontal_bars():
    found = []
    def walk(node):
        try:
            if node.get_role_name() == 'scroll bar' and node.get_state_set().contains(Atspi.StateType.SHOWING):
                box = node.get_component_iface().get_extents(Atspi.CoordType.SCREEN)
                if box.width > 100 and box.width > box.height:
                    found.append((box.x, box.y, box.width, box.height))
            for n in range(node.get_child_count()):
                walk(node.get_child_at_index(n))
        except Exception:
            pass
    walk(Atspi.get_desktop(0))
    return found

with tempfile.TemporaryDirectory(prefix='impress-scrollbars-') as directory:
    tmp = Path(directory)
    env = {**os.environ, 'GDK_BACKEND': 'x11', 'GTK_USE_PORTAL': '0', 'LANGUAGE': 'en'}
    for name in ('XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_DATA_HOME', 'IMPRESS_RECOVERY_DIR'):
        env[name] = str(tmp / name)
    path = Path(__file__).resolve().parents[1] / 'crates/docx/tests/fixtures/mixed.docx'
    wm = subprocess.Popen(['xfwm4', '--compositor=off'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    log = (qa / 'gui.log').open('w')
    app = subprocess.Popen([exe, path], env=env, stdout=log, stderr=subprocess.STDOUT)
    try:
        wait_for_window(app, wm, path.name)
        key('alt+F10')
        time.sleep(2)
        wait(app, lambda: not horizontal_bars(), 'A horizontal scrollbar is visible while the page fits')
        screenshot().save(qa / 'page-fits.png')
        click((600, 500))
        key(*(['ctrl+plus'] * 14))
        wait(app, horizontal_bars, 'Zooming beyond the window did not reveal a horizontal scrollbar')
        screenshot().save(qa / 'zoomed-overflow.png')
        key(*(['ctrl+minus'] * 14))
        wait(app, lambda: not horizontal_bars(), 'The horizontal scrollbar stayed visible after zooming back to fit')
        screenshot().save(qa / 'fit-restored.png')
        print('PASS: the native horizontal scrollbar is hidden at fit, visible at zoom overflow, and hidden again on zoom-out.', flush=True)
    except Exception:
        screenshot().save(qa / 'failure.png')
        raise
    finally:
        if app.poll() is None:
            app.terminate()
        app.wait(timeout=10)
        wm.terminate()
        wm.wait(timeout=10)
        log.close()
