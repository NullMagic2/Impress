"""Verify compiled Typst formatting in native ribbon controls and preview picks."""
from pathlib import Path
exec(compile(Path(__file__).with_name('typst_source_smoke.py').read_text().split('with tempfile.TemporaryDirectory',1)[0],__file__,'exec'),globals())
import csv

def label_point(word):
    # Use the actual rendered colour bands; the 12pt italic word can be too
    # small for reliable OCR on a scaled page preview.
    picture=screenshot();rows={}
    for y in range(270,1080):
        xs=[]
        for x in range(20,780):
            r,g,b=picture.getpixel((x,y))
            coloured=(b>150 and r<100 and g<100) if word=='LOCAL' else (r>150 and g<100 and b<100)
            if coloured:xs.append(x)
        if xs:rows[y]=xs
    groups=[]
    for y,xs in rows.items():
        if not groups or y>groups[-1][-1][0]+2:groups.append([])
        groups[-1].append((y,xs))
    if not groups:return None
    group=groups[-1] if word=='MARKED' else groups[0]
    xs=[x for _,row in group for x in row]
    return ((min(xs)+max(xs))//2,(group[0][0]+group[-1][0])//2)

def font_size():
    png=io.BytesIO();screenshot().crop((296,130,339,153)).resize((172,92)).save(png,format='PNG')
    return subprocess.check_output(['tesseract','stdin','stdout','--psm','7','-c','tessedit_char_whitelist=0123456789'],input=png.getvalue(),stderr=subprocess.DEVNULL).decode().strip()

def colour_count(colour):
    # GTK applies its disabled-control opacity to the swatch, but its hue
    # must still track the compiled text rather than the previous document.
    return sum((r>g+35 and r>b+35) if colour[0]>200 else (b>r+35 and b>g+35) for r,g,b in screenshot().crop((290,158,320,188)).get_flattened_data())

with tempfile.TemporaryDirectory(prefix='impress-source-controls-qa-') as directory:
    tmp=Path(directory);testexe=tmp/'Impress';shutil.copy2(exe,testexe)
    env={**os.environ,'GDK_BACKEND':'x11','GTK_USE_PORTAL':'0','LANGUAGE':'en'}
    for name in ['XDG_CONFIG_HOME','XDG_DATA_HOME','XDG_CACHE_HOME','IMPRESS_RECOVERY_DIR']:env[name]=str(tmp/name)
    wm=subprocess.Popen(['xfwm4','--compositor=off'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    path=tmp/'Format.typ'
    initial='#set text(font: "Arial", size: 20pt, fill: rgb(255,0,0), weight: "bold")\nGLOBAL\n#parbreak()\n#text(size: 12pt, fill: rgb(0,0,255), style: "italic")[LOCAL]\n#parbreak()\n#underline[#highlight(fill: rgb(255,255,0))[MARKED]]\n'
    path.write_text(initial)
    log=(qa/'gui.log').open('w');app=subprocess.Popen([testexe,path],env=env,stdout=log,stderr=subprocess.STDOUT)
    try:
        wait_for_window('Format.typ');key('alt+F10')
        wait(lambda:label_point('GLOBAL') is not None,'Compiled preview did not appear')
        click(label_point('GLOBAL'));wait(lambda:font_size()=='20','Global source size was not reflected in the ribbon')
        key('BackSpace','ctrl+s');assert path.read_text()==initial,'Preview typing changed code behind the read-only preview'
        screenshot().save(qa/'global-20-red.png')
        print('red indicator',colour_count((255,0,0)),flush=True)
        assert colour_count((255,0,0))>5,colour_count((255,0,0))
        screenshot().save(qa/'global-20-red.png')
        click(label_point('LOCAL'));wait(lambda:font_size()=='12','Local source override was not reflected in the ribbon')
        assert colour_count((0,0,255))>5,colour_count((0,0,255))
        screenshot().save(qa/'local-12-blue.png')
        click(label_point('MARKED'));wait(lambda:font_size()=='20','Marked source text did not retain global size')
        screenshot().save(qa/'underline-highlight.png')
        # Graphical view retains the active compiled rendition rather than silently
        # reverting to an unrelated graphical model and stale controls.
        click((40,1132));wait(lambda:'GLOBAL' in ocr(),'Graphical view lost the source rendition')
        wait(lambda:font_size()=='20','Source formatting controls reverted on view switch')
        screenshot().save(qa/'full-source-preview.png')
        # Return to split and edit the global size, preserving the local override.
        click((235,1132));click((1200,500));key('ctrl+a');paste(initial.replace('20pt','30pt'));key('ctrl+s')
        wait(lambda:path.read_text()==initial.replace('20pt','30pt'),'Edited size was not saved')
        wait(lambda:label_point('GLOBAL') is not None,'Updated preview did not appear')
        click(label_point('GLOBAL'));wait(lambda:font_size()=='30','Edited source size did not update ribbon controls')
        screenshot().save(qa/'edited-30.png')
        click(label_point('LOCAL'));wait(lambda:font_size()=='12','Local font size override was lost')
        print('PASS: Native ribbon follows compiled global/local font sizes, red/blue swatches, underline/highlight and preview selection; source view changes retain the rendition.',flush=True)
    finally:
        app.terminate();app.wait(timeout=10);wm.terminate();wm.wait(timeout=5)
