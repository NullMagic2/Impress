"""Verify independent Split pane focus and a single visible insertion caret."""
from pathlib import Path
exec(compile(Path(__file__).with_name('typst_incremental_smoke.py').read_text().split('\nwith tempfile.TemporaryDirectory', 1)[0], __file__, 'exec'), globals())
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

with tempfile.TemporaryDirectory(prefix='impress-pane-focus-') as directory:
    tmp = Path(directory)
    env = {**os.environ, 'GDK_BACKEND': 'x11', 'GTK_IM_MODULE': 'simple', 'GTK_USE_PORTAL': '0', 'LANGUAGE': 'en'}
    for name in ('XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_DATA_HOME', 'IMPRESS_RECOVERY_DIR'):
        env[name] = str(tmp / name)
    path = tmp / 'Focus.typ'
    initial = '#set page(width: 480pt, height: 600pt, margin: 28pt)\n#text(size: 28pt)[Editable paper]\n'
    path.write_text(initial)
    wm = subprocess.Popen(['xfwm4', '--compositor=off'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    log = (qa / 'gui.log').open('w')
    app = subprocess.Popen([exe, path], env=env, stdout=log, stderr=subprocess.STDOUT)
    try:
        wait_for_window(path.name)
        key('alt+F10')
        preview = (0, 300, 770, 1060)
        blue = (32, 85, 184)
        wait(lambda: 'Editable paper' in ocr(preview), 'The page did not render')
        ink = colour_bbox(screenshot(), (100, 310, 600, 365), (0, 0, 0))
        click((ink[2] + 30, (ink[1] + ink[3]) // 2))
        wait(lambda: (f := focused_text()) and f[0] == 'text' and f[2] <= 5, 'Paper did not receive native input focus')
        x('type', '--clearmodifiers', ' PAPER')
        key('ctrl+s')
        expected = initial.replace('paper]', 'paper PAPER]')
        wait(lambda: path.read_text() == expected, 'Paper typing did not edit the shared source')
        wait(lambda: 'PAPER' in ocr(preview), 'Paper edit did not compile')
        wait(lambda: colour_bbox(screenshot(), preview, blue), 'Focused paper caret is missing')
        screenshot().save(qa / 'paper-focused.png')
        click((1200, 440))
        wait(lambda: (f := focused_text()) and f[2] > 300, 'Source did not take focus from the paper')
        wait(lambda: colour_bbox(screenshot(), preview, blue) is None, 'Paper caret remained visible while source was focused')
        key('ctrl+End', 'Return')
        x('type', '--clearmodifiers', '// SOURCE')
        key('ctrl+s')
        expected += '\n// SOURCE'
        wait(lambda: path.read_text() == expected, 'Source typing did not edit the shared buffer')
        time.sleep(1.5)
        assert focused_text()[2] > 300, 'Compilation stole focus from source'
        screenshot().save(qa / 'source-focused.png')
        ink = colour_bbox(screenshot(), (100, 310, 600, 365), (0, 0, 0))
        click((ink[2] + 30, (ink[1] + ink[3]) // 2))
        wait(lambda: (f := focused_text()) and f[0] == 'text' and f[2] <= 5, 'Second paper click did not transfer focus')
        paste(' Ω')
        key('ctrl+s')
        expected = expected.replace('PAPER]', 'PAPER Ω]')
        wait(lambda: path.read_text() == expected, 'Unicode paste in paper failed')
        key('ctrl+z', 'ctrl+s')
        wait(lambda: path.read_text() == expected.replace(' Ω]', ']'), 'Paper undo failed')
        key('ctrl+y', 'ctrl+s')
        wait(lambda: path.read_text() == expected, 'Paper redo failed')
        time.sleep(1.5)
        assert focused_text()[2] <= 5, 'Undo/redo or compilation stole paper focus'
        # A single screenshot may land in the normal caret blink's off phase.
        wait(lambda: colour_bbox(screenshot(), preview, blue), 'Paper caret did not return')
        screenshot().save(qa / 'focus-restored.png')
        print('PASS: focus switches both ways, only the active pane shows a caret, Unicode paste and Undo/Redo retain paper focus.', flush=True)
    except Exception:
        print('Focused widget:', focused_text(), 'Saved source:', repr(path.read_text()), flush=True)
        screenshot().save(qa / 'failure.png')
        raise
    finally:
        if app.poll() is None:
            app.terminate()
        app.wait(timeout=10)
        wm.terminate()
        wm.wait(timeout=10)
        log.close()
