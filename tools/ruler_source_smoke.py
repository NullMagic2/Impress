"""Check both preview arrows against rendered glyphs after a pick and a source edit."""
from pathlib import Path
from itertools import groupby
from PIL import ImageDraw

exec(compile(Path(__file__).with_name('typst_source_smoke.py').read_text().split('with tempfile.TemporaryDirectory',1)[0],__file__,'exec'),globals())

def ink(image, colour):
    # Ignore the toolbar and source editor. The fixture has one paragraph per colour.
    r, g, b = image.convert('RGB').crop((20,300,780,1080)).split()
    from PIL import ImageChops
    channel, other = (r,b) if colour == 'red' else (b,r)
    mask = ImageChops.subtract(channel, ImageChops.lighter(other,g)).point(lambda v: 255 if v>25 else 0)
    box = mask.getbbox()
    if box:
        return box[0]+20, box[2]+19, (box[1]+box[3])//2+300

def aligned(label, colour):
    image = screenshot().convert('RGB')
    bounds = ink(image, colour)
    if not bounds:
        return False
    left, right, y = bounds
    for row in range(268,285):
        centers = []
        for dark, group in groupby(range(20,780), lambda x: max(image.getpixel((x,row)))<190):
            xs = list(group)
            if dark and 7<=len(xs)<=13:
                centers.append((xs[0]+xs[-1])/2)
        if len(centers)!=2 or max(abs(centers[0]-left),abs(centers[1]-right))>2:
            continue
        draw = ImageDraw.Draw(image)
        for x in centers:
            draw.line((x,row,x,y+8),fill='magenta')
        image.save(qa/(label+'-verification.png'))
        print(label, 'arrows',centers,'text',[left,right],flush=True)
        return True
    image.save(qa/(label+'-pending.png'))
    return False

with tempfile.TemporaryDirectory(prefix='impress-ruler-source-') as directory:
    tmp = Path(directory)
    env = {**os.environ,'GDK_BACKEND':'x11','GTK_USE_PORTAL':'0','LANGUAGE':'en'}
    for name in ('XDG_CONFIG_HOME','XDG_DATA_HOME','XDG_CACHE_HOME','IMPRESS_RECOVERY_DIR'):
        env[name]=str(tmp/name)
    wm=subprocess.Popen(['xfwm4','--compositor=off'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    path=tmp/'Ruler.typ'
    source='#set text(size: 20pt)\n#align(center)[#text(fill: red)[Centered heading]]\n\n#text(fill: blue)[Body]'
    path.write_text(source)
    log=(qa/'gui.log').open('w')
    app=subprocess.Popen([exe,path],env=env,stdout=log,stderr=subprocess.STDOUT)
    try:
        wait_for_window('Ruler.typ');key('alt+F10')
        for colour in ('red','blue'):
            wait(lambda:ink(screenshot(),colour),'Missing rendered paragraph')
            left,right,y=ink(screenshot(),colour)
            click(((left+right)//2,y))
            wait(lambda:aligned('clicked-'+colour,colour),'Ruler did not follow preview click')
        click((1200,470));key('ctrl+a');paste(source.replace('[Body]','[Longer body paragraph]'))
        wait(lambda:ink(screenshot(),'blue') and ink(screenshot(),'blue')[1]>right+25,'Source did not recompile')
        wait(lambda:aligned('source-edit','blue'),'Ruler did not follow the source edit')
    finally:
        app.terminate();app.wait(timeout=10);wm.terminate();wm.wait(timeout=5);log.close()
