"""Test pending saves and close on a disposable Linux Xvfb desktop.

Run with the same 1600x1150 display and dependencies as typst_focus_smoke.py,
plus a C compiler. A test-only fsync wrapper simulates a slow or failed disk;
the application has no test delay or failure hooks.
"""
from pathlib import Path
import os, subprocess, tempfile, time, zipfile
from ui_support import click, exe, key, ns, paste, qa, screenshot, text, wait_for_window, x


def titles():
    result = subprocess.run(['xdotool', 'search', '--onlyvisible', '--class', '^Impress$'], capture_output=True, text=True)
    return [x('getwindowname', w) for w in result.stdout.splitlines()] if result.returncode == 0 else []


def until(check, message, seconds=20):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if check():
            return
        time.sleep(.1)
    screenshot().save(qa / 'failure.png')
    raise AssertionError(message)


with tempfile.TemporaryDirectory(prefix='impress-save-close-repro-') as directory:
    tmp = Path(directory)
    env = {**os.environ, 'GDK_BACKEND': 'x11', 'GTK_USE_PORTAL': '0', 'LANGUAGE': 'en'}
    for setting in ('XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_DATA_HOME', 'IMPRESS_RECOVERY_DIR'):
        env[setting] = str(tmp / setting)
    shim = tmp / 'delay.c'
    shim.write_text(r'''
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
int fsync(int fd) {
    char link[64], path[4096];
    snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
    ssize_t n = readlink(link, path, sizeof(path)-1);
    if (n > 0) {
        path[n] = 0;
        if (strstr(path, "impress-save-close-repro-") && strstr(path, ".Saved-")) {
            usleep(1500000);
            const char *fail = getenv("IMPRESS_TEST_FAIL_FLAG");
            if (fail && unlink(fail) == 0) {errno = EIO; return -1;}
        }
    }
    int (*real_sync)(int) = dlsym(RTLD_NEXT, "fsync");
    return real_sync(fd);
}
''')
    library = tmp / 'delay.so'
    subprocess.run(['cc', '-shared', '-fPIC', str(shim), '-o', str(library), '-ldl'], check=True)
    env['LD_PRELOAD'] = str(library)
    wm = subprocess.Popen(['xfwm4', '--compositor=off'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        cases = [('docx', 'document', ''), ('docx', 'document', 'newer'), ('docx', 'window', 'failure')]
        for index, (kind, close, extra) in enumerate(cases):
            name = f'{kind}-{close}-{extra or "unchanged"}'
            if os.environ.get('IMPRESS_SAVE_TEST_FILTER', '') not in name: continue
            docx = tmp / f'Saved-{index}.docx'
            with zipfile.ZipFile(docx, 'w', zipfile.ZIP_DEFLATED) as z:
                z.writestr('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
                z.writestr('_rels/.rels', '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
                z.writestr('word/document.xml', f'<w:document xmlns:w="{ns["w"]}"><w:body><w:p><w:r><w:t>Saved text</w:t></w:r></w:p><w:sectPr/></w:body></w:document>')
            path = docx
            flag = tmp / 'fail-next-sync'
            if extra == 'failure': flag.touch()
            log = (qa / (name + '.log')).open('w')
            app = subprocess.Popen([exe, path], env={**env, 'IMPRESS_TEST_FAIL_FLAG': str(flag)}, stdout=log, stderr=subprocess.STDOUT)
            try:
                wait_for_window(app, wm, path.name)
                key('alt+F10'); time.sleep(1)
                click((560, 405))
                key('ctrl+End'); paste(' changed')
                until(lambda: any(t.endswith(' *') for t in titles()), 'Fixture was not edited')
                key('ctrl+s')
                if extra == 'newer': x('type', '--clearmodifiers', ' newer')
                key('ctrl+w' if close == 'document' else 'alt+F4')
                assert not any('Close document' in t or 'Close Impress' in t for t in titles()), 'A pending save opened an unsaved-changes dialog'
                if extra:
                    time.sleep(2)
                    assert app.poll() is None and any(t.endswith(' *') for t in titles()), 'Newer/failed changes must stay open and dirty'
                    key('ctrl+s'); time.sleep(2)
                    assert app.poll() is None and any(path.name in t for t in titles()), 'A cancelled close leaked into the next save'
                    assert not any(t.endswith(' *') for t in titles()), 'Successful retry must mark clean'
                    key('alt+F4')
                    until(lambda: app.poll() is not None, 'A saved document still warned on close')
                else:
                    until(lambda: any('Untitled.impress' in t for t in titles()), 'Document did not close after its pending save')
                    # The completed save must contain the actual edit.
                    assert 'changed' in text(path)
                    key('alt+F4')
                    until(lambda: app.poll() is not None, 'Clean blank window did not close')
                print('PASS', name, flush=True)
            finally:
                if app.poll() is None: app.terminate()
                app.wait(timeout=10); log.close()
    finally:
        wm.terminate(); wm.wait(timeout=10)
