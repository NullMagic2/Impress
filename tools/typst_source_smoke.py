"""Exercise editable Typst and Enter proofing on a disposable Xvfb desktop.

Usage: dbus-run-session -- xvfb-run -a -s '-screen 0 1600x1150x24' \
  /usr/bin/python3 tools/typst_source_smoke.py /path/to/Impress --output /tmp/source-qa
Requires xdotool, xfwm4, tesseract, Pillow and PyGObject/GTK3.
"""
from pathlib import Path
exec(compile(Path(__file__).with_name('unicode_selection_smoke.py').read_text().split('cases=[',1)[0],__file__,'exec'),globals())
import io, shutil

def ocr(box=None):
    png=io.BytesIO(); picture=screenshot(); (picture.crop(box) if box else picture).save(png,format='PNG')
    return subprocess.check_output(['tesseract','stdin','stdout','--psm','11'],input=png.getvalue(),stderr=subprocess.DEVNULL).decode()

def wait(check, message, seconds=35):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        if app.poll() is not None: raise AssertionError('Impress exited')
        if check(): return
        time.sleep(.4)
    screenshot().save(qa/'failure.png');raise AssertionError(message)

def copied():
    key('ctrl+a','ctrl+c')
    return subprocess.check_output(['/usr/bin/python3','-c',"import gi;gi.require_version('Gtk','3.0');from gi.repository import Gtk,Gdk;print(Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text(),end='')"],text=True,timeout=15)

def assert_source(expected):
    actual=copied()
    if actual != expected:
        screenshot().save(qa/'failure.png')
        raise AssertionError(f'Source mismatch: {actual!r} != {expected!r}')

def paste(value):
    code="import gi,sys;gi.require_version('Gtk','3.0');from gi.repository import Gtk,Gdk;c=Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD);c.set_text(sys.argv[1],-1);print('READY',flush=True);Gtk.main()"
    owner=subprocess.Popen(['/usr/bin/python3','-c',code,value],stdout=subprocess.PIPE,text=True)
    try:
        assert owner.stdout.readline().strip()=='READY'
        key('ctrl+v');time.sleep(.3)
    finally:
        owner.terminate();owner.wait(timeout=5)

with tempfile.TemporaryDirectory(prefix='impress-source-qa-') as directory:
    tmp=Path(directory);testexe=tmp/'Impress';shutil.copy2(exe,testexe)
    env={**os.environ,'GDK_BACKEND':'x11','GTK_USE_PORTAL':'0','LANGUAGE':'en'}
    for name in ['XDG_CONFIG_HOME','XDG_DATA_HOME','XDG_CACHE_HOME','IMPRESS_RECOVERY_DIR']:env[name]=str(tmp/name)
    wm=subprocess.Popen(['xfwm4','--compositor=off'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    path=tmp/'Source.typ';initial='#set page(width: 160mm, height: 160mm)\n#text(fill: red, size: 24pt)[SOURCE ONE]\n'
    path.write_text(initial)
    log=(qa/'gui.log').open('w');app=subprocess.Popen([testexe,path],env=env,stdout=log,stderr=subprocess.STDOUT)
    try:
        wait_for_window('Source.typ');key('alt+F10');time.sleep(1)
        wait(lambda:'SOURCE ONE' in ocr((0,300,780,1080)),'Source preview did not render')
        screenshot().save(qa/'initial-preview.png')
        click((1200,450));assert_source(initial)
        changed='#set page(width: 160mm, height: 160mm)\n#text(fill: red, size: 24pt)[RED CHECK]\n#pagebreak()\nSECOND PAGE\n// Ελληνικά "quotes"\n'
        paste(changed);key('Return');x('type','--clearmodifiers','// ENTER CHECK');changed+='\n// ENTER CHECK';key('ctrl+s')
        wait(lambda:path.read_text()==changed,'Exact edited source did not save')
        wait(lambda:'RED CHECK' in ocr((0,300,780,1080)),'Edited source did not update preview')
        red=sum(r>160 and g<100 and b<100 for r,g,b in screenshot().crop((0,300,780,1080)).get_flattened_data())
        assert red>100,red
        screenshot().save(qa/'edited-preview.png')
        subprocess.run(['setxkbmap','-layout','gr','-option',''],check=True)
        assert_source(changed);key('ctrl+s')
        subprocess.run(['setxkbmap','-layout','us','-option',''],check=True)
        click((775,1102));wait(lambda:'SECOND PAGE' in ocr((0,300,780,1080)),'Preview page navigation failed')
        click((20,1102));wait(lambda:'RED CHECK' in ocr((0,300,780,1080)),'Previous preview page did not restore')
        print('PASS: Native source editing saves exact Unicode/comments and updates a colored preview.',flush=True)
        # Typst and Split view switches preserve the buffer.
        click((125,1132));time.sleep(.5);click((1200,450));assert_source(changed)
        click((235,1132));time.sleep(.5);click((1200,450));assert_source(changed)
        paste('#text(');key('ctrl+s')
        wait(lambda:path.read_text()=='#text(','Incomplete Typst source was not retained')
        wait(lambda:'source has errors' in ocr(),'Compilation error was not displayed')
        screenshot().save(qa/'syntax-error.png')
        key('ctrl+z');wait(lambda:'Typst preview' in ocr((0,210,780,300)),'Source Undo did not restore preview')
        # Undo should keep the current preview page. Navigate back explicitly
        # before checking the first page's content.
        click((20,1102));wait(lambda:'RED CHECK' in ocr((0,300,780,1080)),'Source Undo did not restore the first page')
        click((1200,450))
        assert_source(changed)
        key('ctrl+y');assert_source('#text(')
        key('ctrl+z','ctrl+s');wait(lambda:path.read_text()==changed,'Undo source was not saved')
        print('PASS: View changes retain source; syntax errors preserve the last good preview; model Undo/Redo restores source.',flush=True)
        app.terminate();app.wait(timeout=10)
        # Synthetic Heading -> Normal transition with inherited English defaults.
        doc=tmp/'Language.docx'
        n=ns['w']
        with zipfile.ZipFile(doc,'w',zipfile.ZIP_DEFLATED) as z:
            z.writestr('[Content_Types].xml','<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>')
            z.writestr('_rels/.rels','<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
            z.writestr('word/_rels/document.xml.rels','<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="styles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>')
            z.writestr('word/styles.xml',f'<w:styles xmlns:w="{n}"><w:docDefaults><w:rPrDefault><w:rPr><w:lang w:val="en-US"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:sz w:val="22"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="Heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:rPr><w:sz w:val="40"/></w:rPr></w:style></w:styles>')
            z.writestr('word/document.xml',f'<w:document xmlns:w="{n}"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Ελληνική γλώσσα</w:t></w:r></w:p><w:sectPr/></w:body></w:document>')
        app=subprocess.Popen([testexe,doc],env=env,stdout=log,stderr=subprocess.STDOUT)
        wait_for_window('Language.docx');key('alt+F10');time.sleep(2)
        click((800,425));key('ctrl+End','Return','Return');x('type','--clearmodifiers','abc');key('Return','ctrl+s')
        def retained():
            with zipfile.ZipFile(doc) as z: tree=ET.fromstring(z.read('word/document.xml'))
            paragraphs=tree.findall('w:body/w:p',ns)
            if len(paragraphs)!=4:return False
            for p in paragraphs[1:]:
                langs=p.findall('.//w:lang',ns)
                if not any(l.get('{'+n+'}val')=='el-GR' for l in langs):return False
            return True
        wait(retained,'Greek dictionary was lost across native Enter/style transitions')
        screenshot().save(qa/'enter-language.png')
        print('PASS: Native Enter carries inferred Greek through Heading -> Normal, consecutive blank paragraphs and subsequent Latin typing; saved DOCX retains el-GR.',flush=True)
    finally:
        app.terminate();app.wait(timeout=10);log.close();wm.terminate();wm.wait(timeout=10)
