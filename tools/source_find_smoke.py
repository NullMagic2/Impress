"""Native Typst code search regression; run on a disposable Xvfb desktop."""
from pathlib import Path
exec(compile(Path(__file__).with_name('typst_source_smoke.py').read_text().split('with tempfile.TemporaryDirectory',1)[0],__file__,'exec'),globals())
def ClipboardText():
    return subprocess.check_output(['/usr/bin/python3','-c',"import gi;gi.require_version('Gtk','3.0');from gi.repository import Gtk,Gdk;print(Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text(),end='')"],text=True,timeout=15)
with tempfile.TemporaryDirectory(prefix='impress-code-find-qa-') as directory:
    tmp=Path(directory);testexe=tmp/'Impress';shutil.copy2(exe,testexe)
    env={**os.environ,'GDK_BACKEND':'x11','GTK_USE_PORTAL':'0','LANGUAGE':'en'}
    for name in ['XDG_CONFIG_HOME','XDG_DATA_HOME','XDG_CACHE_HOME','IMPRESS_RECOVERY_DIR']:env[name]=str(tmp/name)
    wm=subprocess.Popen(['xfwm4','--compositor=off'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    path=tmp/'Search.typ'
    initial='#set text(size: 20pt)\n// 😀 e\u0301\nΛέξη λέξη λέξεις\nλέξη\n'
    path.write_text(initial)
    log=(qa/'gui.log').open('w');app=subprocess.Popen([testexe,path],env=env,stdout=log,stderr=subprocess.STDOUT)
    try:
        wait_for_window('Search.typ');key('alt+F10');time.sleep(2)
        screenshot().save(qa/'initial.png')
        click((1550,250));time.sleep(.5)
        screenshot().save(qa/'search-open.png')
        print(ocr((800,230,1600,450)),flush=True)
        paste('λέξη');time.sleep(.7)
        screenshot().save(qa/'query.png')
        print(ocr((800,230,1600,450)),flush=True)
        # Keyboard focus stays in Find across syntax highlighting/preview polling.
        key('ctrl+a','ctrl+c');assert ClipboardText()=='λέξη'
        key('Return');wait(lambda:'Match 1 of 3' in ocr((800,260,1600,365)),'Next did not select first Unicode match')
        click((1440,280));wait(lambda:'Match 3 of 3' in ocr((800,260,1600,365)),'Previous did not wrap')
        click((1050,280));key('ctrl+h');paste('όρος');key('Return','ctrl+s')
        expected=initial.rsplit('λέξη',1)[0]+'όρος'+initial.rsplit('λέξη',1)[1]
        wait(lambda:path.read_text()==expected,'Replace changed the wrong Unicode range')
        key('Escape','ctrl+z','ctrl+s');wait(lambda:path.read_text()==initial,'Single Replace Undo failed')
        key('ctrl+Home','ctrl+h');paste('όρος');click((1518,313));key('ctrl+s')
        expected=initial.replace('Λέξη','όρος').replace('λέξη','όρος')
        wait(lambda:path.read_text()==expected,'Replace All did not replace exactly three code matches')
        key('Escape','ctrl+z','ctrl+s');wait(lambda:path.read_text()==initial,'Replace All was not one Undo step')
        key('ctrl+y','ctrl+s');wait(lambda:path.read_text()==expected,'Replace All Redo failed')
        key('ctrl+z','ctrl+s','ctrl+f');paste('missing-word');time.sleep(.6)
        status=ocr((800,260,1600,365));print('No-match status:',status,flush=True)
        assert '0 matches' in status or 'O matches' in status
        click((1518,313));key('Escape','ctrl+s');assert path.read_text()==initial
        # Find/replace shortcuts remain physical-key based on a Greek layout.
        subprocess.run(['setxkbmap','-layout','gr','-option',''],check=True)
        key('ctrl+f');paste('λέξη');time.sleep(.5)
        assert '3 matches' in ocr((800,260,1600,365))
        key('Escape');subprocess.run(['setxkbmap','-layout','us','-option',''],check=True)
        screenshot().save(qa/'finished-search.png')
        print('PASS: Code-only Unicode Find/Previous/Next, Replace/Replace All, one-step Undo/Redo, no-match handling and Greek-layout shortcuts.',flush=True)
    except BaseException:
        screenshot().save(qa/'failure.png');raise
    finally:
        app.terminate();app.wait(timeout=10);wm.terminate();wm.wait(timeout=5)
