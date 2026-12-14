"""Test a real clipboard paste, narrow preview update and Ctrl-click links.

  dbus-run-session -- xvfb-run -a -s '-screen 0 1600x1150x24' \
    /usr/bin/python3 tools/typst_link_paste_smoke.py /path/to/Impress --output /tmp/typst-links

The isolated desktop registers a browser stub, so Ctrl-click is checked without
opening the Internet or changing the user's preferred browser.
"""
from pathlib import Path
import shlex

exec(compile(Path(__file__).with_name('typst_incremental_smoke.py').read_text().split('\nwith tempfile.TemporaryDirectory', 1)[0], __file__, 'exec'), globals())
os.environ['GDK_BACKEND'] = 'x11'  # The clipboard owner must use the same display as Impress.

with tempfile.TemporaryDirectory(prefix='impress-typst-url-') as directory:
    tmp = Path(directory)
    env = {**os.environ, 'GTK_IM_MODULE': 'simple', 'GTK_USE_PORTAL': '0', 'LANGUAGE': 'en'}
    for var in ('XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_DATA_HOME', 'IMPRESS_RECOVERY_DIR'):
        env[var] = str(tmp / var)
    desktop = tmp / 'XDG_DATA_HOME' / 'applications'
    desktop.mkdir(parents=True)
    settings = tmp / 'XDG_CONFIG_HOME'
    settings.mkdir()
    hits = tmp / 'opened-urls'
    browser = tmp / 'capture-browser'
    browser.write_text('#!/bin/sh\nprintf "%s\\n" "$1" >> ' + shlex.quote(str(hits)) + '\n')
    browser.chmod(0o755)
    env['BROWSER'] = str(browser)
    (desktop / 'capture-browser.desktop').write_text('[Desktop Entry]\nType=Application\nName=Capture Test Browser\n'
        f'Exec={browser} %u\nNoDisplay=true\nMimeType=x-scheme-handler/https;x-scheme-handler/http;\n')
    (settings / 'mimeapps.list').write_text('[Default Applications]\nx-scheme-handler/https=capture-browser.desktop\n'
        'x-scheme-handler/http=capture-browser.desktop\n')
    subprocess.run(['update-desktop-database', desktop], check=True)
    path = tmp / 'Links.typ'
    initial = ('#set page(width: 480pt, height: 600pt, margin: 28pt)\n'
               '#text(size: 28pt)[#link("https://example.org/keep")[Existing link]]\n\n'
               '#text(size: 28pt)[Paste here]\n\n#v(40pt)\n'
               '#rect(width: 190pt, height: 35pt, fill: rgb("#20654c"))\n'
               '#pagebreak()\n#text(size: 28pt)[Unchanged page two]\n')
    path.write_text(initial)
    wm = subprocess.Popen(['xfwm4', '--compositor=off'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    log = (qa / 'gui.log').open('w')
    app = subprocess.Popen([exe, path], env=env, stdout=log, stderr=subprocess.STDOUT)
    try:
        wait_for_window(path.name)
        key('alt+F10')
        preview = (0, 270, 770, 1060)
        wait(lambda: 'Paste here' in ocr(preview), 'Initial compiled preview was not shown')
        before = screenshot()
        green = colour_bbox(before, preview, (32, 101, 76))
        assert green, 'The stable reference rectangle is missing'
        x0, y0, x1, y1 = green
        areas = (x0 - 6, max(preview[1], y0 - 235), x0 + 470, y0 - 10)
        # Locate the two lines by scanline ink, independently of DPI or font fallback.
        part = before.crop(areas).convert('RGB')
        black_rows = [y for y in range(part.height) if any(part.getpixel((x, y)) == (0, 0, 0) for x in range(part.width))]
        split_at = max(zip(black_rows, black_rows[1:]), key=lambda pair: pair[1]-pair[0])[1] + areas[1]
        upper = (areas[0], areas[1], areas[2], split_at - 3)
        lower = (areas[0], split_at, areas[2], areas[3])
        old_link = colour_bbox(before, upper, (0, 0, 0))
        edit = colour_bbox(before, lower, (0, 0, 0))
        assert old_link and edit
        before.save(qa / 'initial-preview.png')
        print('Preview click bounds:', old_link, edit, 'regions:', upper, lower, flush=True)
        click((edit[2] + 3, (edit[1] + edit[3]) // 2))
        blue = (32, 85, 184)
        wait(lambda: colour_bbox(screenshot(), lower, blue), 'Caret did not follow the click')
        before = screenshot()
        before.save(qa / 'before-paste.png')
        paste(' UOL.com.br')
        assert colour_bbox(screenshot(), lower, blue), 'Caret vanished while the paste was compiling'
        key('ctrl+s')
        wait(lambda: 'https://UOL.com.br' in path.read_text(), 'Pasted domain did not become a source link')
        source = path.read_text()
        assert '#link("https://example.org/keep")[Existing link]' in source
        assert '[Paste here #link("https://UOL.com.br")[' in source, source
        wait(lambda: colour_bbox(screenshot(), lower, (5, 99, 193)), 'The pasted link did not render in the preview')
        after = screenshot()
        after.save(qa / 'after-paste.png')
        pasted_link = colour_bbox(after, lower, (5, 99, 193))
        caret = colour_bbox(after, lower, blue)
        assert caret and caret[0] > edit[2], (edit, caret)
        # The ruler and caret also move independently of the document. Sample
        # only the first line's glyphs, not their surrounding overlay regions.
        old_ink = (old_link[0]-1, old_link[1]-1, old_link[2]+2, old_link[3]+2)
        assert ImageChops.difference(before.crop(old_ink), after.crop(old_ink)).getbbox() is None, 'The existing link changed visually'
        stable = (x0-10, y0-8, x1+10, y1+12)
        assert ImageChops.difference(before.crop(stable), after.crop(stable)).getbbox() is None
        screenshot().save(qa / 'pasted-link-and-caret.png')
        key('Home')
        wait(lambda: colour_bbox(screenshot(), lower, blue) != caret, 'The caret did not move from the end of the pasted link')
        without_caret = screenshot()
        label_ink = (pasted_link[0]-1, pasted_link[1]-1, pasted_link[2]+3, pasted_link[3]+2)
        covered = [(a, b) for a, b in zip(after.crop(label_ink).convert('RGB').getdata(),
                                            without_caret.crop(label_ink).convert('RGB').getdata())
                   if a == (255, 255, 255) and b != (255, 255, 255)]
        assert not covered, 'The caret erased some of the URL glyphs'
        for bounds, target in [(old_link, 'https://example.org/keep'), (pasted_link, 'https://uol.com.br')]:
            px, py = (bounds[0] + bounds[2]) // 2, (bounds[1] + bounds[3]) // 2
            x('keydown', 'Control_L', 'mousemove', px * scale, py * scale, 'click', 1, 'keyup', 'Control_L')
            wait(lambda: hits.exists() and target in hits.read_text().lower(), f'Ctrl-click did not follow {target}', seconds=10)
        print('PASS: Paste retained the original hyperlink, updated a local region, left the caret visible, and allowed Ctrl-clicking both URLs.', flush=True)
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
