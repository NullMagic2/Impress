"""Shared X11 input, document and screenshot helpers for the native UI checks."""
from pathlib import Path
import os, subprocess, time, zipfile
import xml.etree.ElementTree as ET
import argparse
parser=argparse.ArgumentParser(description="Run an Impress UI check on an isolated X11 display")
parser.add_argument('executable',type=Path)
parser.add_argument('--output',type=Path,required=True)
args=parser.parse_args()
exe=args.executable.resolve()
qa=args.output.resolve();qa.mkdir(parents=True,exist_ok=True)
def x(*args):
    return subprocess.check_output(['xdotool',*map(str,args)],text=True,timeout=10).strip()
def key(*keys):
    x('key',*keys);time.sleep(.3)
def click(where):
    x('mousemove',*where,'click',1);time.sleep(.3)
def wait_for_window(app,wm,name):
    deadline=time.monotonic()+30
    while time.monotonic()<deadline:
        if wm.poll() is not None:
            raise AssertionError('Window manager exited; see keyboard-wm.log')
        if app.poll() is not None:
            raise AssertionError('Impress exited; see keyboard-gui.log')
        result=subprocess.run(['xdotool','search','--onlyvisible','--class','^Impress$'],capture_output=True,text=True)
        if result.returncode==0 and result.stdout.strip():
            # GTK publishes the UTF-8 title through _NET_WM_NAME; older
            # xdotool search --name only checks the legacy WM_NAME.
            for window in result.stdout.strip().splitlines():
                if name in x('getwindowname',window):
                    x('windowactivate','--sync',window)
                    return
        time.sleep(.1)
    screenshot().save(qa/'keyboard-startup.png')
    raise AssertionError('Impress did not open the test document')
def screenshot():
    from PIL import ImageGrab
    return ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
ns={'w':'http://schemas.openxmlformats.org/wordprocessingml/2006/main'}
def text(path):
 try:
  with zipfile.ZipFile(path) as z:
   r=ET.fromstring(z.read('word/document.xml'))
   return '\n'.join(''.join(t.text or '' for t in p.findall('.//w:t',ns)) for p in r.findall('.//w:body/w:p',ns))
 except (zipfile.BadZipFile,FileNotFoundError):return None
import io

def ocr(box=None):
    png=io.BytesIO(); picture=screenshot(); (picture.crop(box) if box else picture).save(png,format='PNG')
    return subprocess.check_output(['tesseract','stdin','stdout','--psm','11'],input=png.getvalue(),stderr=subprocess.DEVNULL).decode()

def wait(app, check, message, seconds=35):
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

from PIL import ImageChops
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
