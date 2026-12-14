"""Exercise the Split view source caret and partial preview refresh on GTK.

Run on an isolated display, as with typst_source_smoke.py:
  dbus-run-session -- xvfb-run -a -s '-screen 0 1600x1150x24' \
    /usr/bin/python3 tools/typst_incremental_smoke.py /path/to/Impress --output /tmp/typst-incremental
"""
from pathlib import Path

from PIL import ImageChops

exec(compile(Path(__file__).with_name('typst_source_smoke.py').read_text().split('with tempfile.TemporaryDirectory', 1)[0], __file__, 'exec'), globals())

scale = int(os.environ.get('GDK_SCALE', '1'))
if scale != 1:
    capture = screenshot

    def screenshot():
        from PIL import Image
        picture = capture()
        return picture.resize((picture.width // scale, picture.height // scale), Image.Resampling.NEAREST)

    def click(where):
        x('mousemove', *(coordinate * scale for coordinate in where), 'click', 1)
        time.sleep(.3)


def colour_bbox(picture, bounds, rgb):
    region = picture.crop(bounds).convert('RGB')
    pixels = region.load()
    points = [(x, y) for y in range(region.height) for x in range(region.width) if pixels[x, y] == rgb]
    if not points:
        return None
    xs, ys = zip(*points)
    return min(xs) + bounds[0], min(ys) + bounds[1], max(xs) + bounds[0], max(ys) + bounds[1]


with tempfile.TemporaryDirectory(prefix='impress-typst-incremental-') as directory:
    tmp = Path(directory)
    env = {**os.environ, 'GDK_BACKEND': 'x11', 'GTK_IM_MODULE': 'simple', 'GTK_USE_PORTAL': '0', 'LANGUAGE': 'en'}
    for var in ('XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_DATA_HOME', 'IMPRESS_RECOVERY_DIR'):
        env[var] = str(tmp / var)
    path = tmp / 'Incremental.typ'
    initial = ('#set page(width: 480pt, height: 600pt, margin: 28pt)\n'
               '#text(size: 28pt)[First editable line]\n'
               '#v(55pt)\n#rect(width: 190pt, height: 35pt, fill: rgb("#20654c"))\n'
               '#pagebreak()\n#text(size: 28pt)[Unchanged page two]\n')
    path.write_text(initial)
    wm = subprocess.Popen(['xfwm4', '--compositor=off'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    log = (qa / 'gui.log').open('w')
    app = subprocess.Popen([exe, path], env=env, stdout=log, stderr=subprocess.STDOUT)
    try:
        wait_for_window(path.name)
        key('alt+F10')
        time.sleep(1)
        preview = (0, 270, 770, 1060)
        wait(lambda: 'First editable line' in ocr(preview), 'First page did not render')
        before = screenshot()
        green = colour_bbox(before, preview, (32, 101, 76))
        assert green, 'The unchanged reference object was not rendered'
        x0, y0, x1, y1 = green
        line = (x0 - 6, max(preview[1], y0 - 175), x0 + 400, y0 - 10)
        ink = colour_bbox(before, line, (0, 0, 0))
        assert ink, 'No preview text ink found'
        click((ink[2] + 3, (ink[1] + ink[3]) // 2))
        blue = (32, 85, 184)
        wait(lambda: colour_bbox(screenshot(), line, blue), 'Preview caret was not visible after clicking text')
        caret_before = colour_bbox(screenshot(), line, blue)
        assert abs(caret_before[0] - ink[2]) < 8, (caret_before, ink)
        screenshot().save(qa / 'before-edit.png')
        x('key', '--clearmodifiers', 'space', 'N', 'E', 'W')
        # Take a frame before the debounced compile can replace the last good page.
        assert colour_bbox(screenshot(), line, blue), 'Caret disappeared during a pending render'
        key('ctrl+s')
        expected = initial.replace('editable line]', 'editable line NEW]')
        wait(lambda: path.read_text() != initial, 'Typing did not edit the source', seconds=12)
        assert path.read_text() == expected, path.read_text()
        wait(lambda: 'First editable line NEW' in ocr(preview), 'Edited line did not appear')
        after = screenshot()
        caret_after = colour_bbox(after, line, blue)
        assert caret_after and caret_after[0] > caret_before[0] + 8, (caret_before, caret_after)
        stable = (max(0, x0-20), y0-8, x1+20, y1+20)
        assert ImageChops.difference(before.crop(stable), after.crop(stable)).getbbox() is None, 'Unchanged area of the page changed'
        key('Left')
        wait(lambda: (caret := colour_bbox(screenshot(), line, blue)) and caret[0] < caret_after[0],
             'Arrow-key movement in source did not move the preview caret')
        screenshot().save(qa / 'after-edit.png')
        print('PASS: Split preview click, caret through debounce, source keyboard movement, local repaint, and exact saved source.', flush=True)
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
