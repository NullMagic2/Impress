"""Check blank-paper and whitespace clicks in Split, with Find open."""
from pathlib import Path
exec(compile(Path(__file__).with_name('typst_incremental_smoke.py').read_text().split('\nwith tempfile.TemporaryDirectory', 1)[0], __file__, 'exec'), globals())

with tempfile.TemporaryDirectory(prefix='impress-paper-click-') as directory:
    tmp = Path(directory)
    env = {**os.environ, 'GDK_BACKEND': 'x11', 'GTK_IM_MODULE': 'simple', 'GTK_USE_PORTAL': '0', 'LANGUAGE': 'en'}
    for name in ('XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_DATA_HOME', 'IMPRESS_RECOVERY_DIR'):
        env[name] = str(tmp / name)
    path = tmp / 'Blank.typ'
    initial = '#set page(width: 480pt, height: 600pt, margin: 28pt)\n#set text(size: 28pt)\n// Empty paper'
    path.write_text(initial)
    wm = subprocess.Popen(['xfwm4', '--compositor=off'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    log = (qa / 'gui.log').open('w')
    app = subprocess.Popen([exe, path], env=env, stdout=log, stderr=subprocess.STDOUT)
    try:
        wait_for_window(path.name)
        key('alt+F10')
        preview = (0, 270, 770, 1060)
        blue = (32, 85, 184)
        wait(lambda: 'Typst preview' in ocr(), 'Split preview did not open')
        time.sleep(2)
        click((1200, 450))
        key('ctrl+f')
        wait(lambda: 'Match case' in ocr(), 'Find bar did not open')
        # Deliberately click the middle of the empty paper, far from its
        # first text position, as in the reported screenshot.
        click((400, 600))
        wait(lambda: colour_bbox(screenshot(), preview, blue), 'Empty paper did not show a caret')
        x('type', '--clearmodifiers', 'First editable text')
        key('ctrl+s')
        expected = initial + '\nFirst editable text'
        wait(lambda: path.read_text() == expected, 'Blank-paper click did not accept typing')
        wait(lambda: 'First editable text' in ocr(preview), 'Text was not rendered')
        picture = screenshot()
        ink = colour_bbox(picture, preview, (0, 0, 0))
        assert ink, 'Missing text on the paper'
        # Pick well beyond the short line. The caret must go to its end.
        click((ink[2] + 130, (ink[1] + ink[3]) // 2))
        x('type', '--clearmodifiers', ' appended')
        key('ctrl+s')
        wait(lambda: path.read_text() == expected + ' appended', 'Whitespace click did not select the line end')
        wait(lambda: 'appended' in ocr(preview), 'Appended text did not render')
        assert colour_bbox(screenshot(), preview, blue), 'Caret disappeared after rendering'
        screenshot().save(qa / 'paper-clicks.png')
        print('PASS: empty paper and whitespace accept clicks and typing with Find open; caret survives recompilation.', flush=True)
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
