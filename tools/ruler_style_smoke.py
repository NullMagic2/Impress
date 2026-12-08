#!/usr/bin/env python3
"""Native 2x ruler regression: style inheritance, direct indents, tabs and Undo/Redo.

Run inside a 3198x2300 Xvfb display with GDK_SCALE=2. Arguments: Impress executable,
output directory. All documents/settings are temporary; no user files are changed.
"""
from pathlib import Path
import os,sys,subprocess,tempfile,time,zipfile,xml.etree.ElementTree as ET
from PIL import ImageGrab, ImageDraw
from itertools import groupby
exe=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]);out.mkdir(parents=True,exist_ok=True)
def x(*args):return subprocess.check_output(["xdotool",*map(str,args)],text=True,timeout=10).strip()
def key(*args):x("key",*args);time.sleep(.3)
w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
with tempfile.TemporaryDirectory(prefix="impress-ruler-drag-") as d:
 tmp=Path(d);doc=tmp/"Ruler positioning.docx"
 with zipfile.ZipFile(doc,"w") as z:
  z.writestr("[Content_Types].xml",'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
  z.writestr("_rels/.rels",'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
  z.writestr("word/_rels/document.xml.rels",'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="styles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>')
  z.writestr("word/styles.xml",f'<w:styles xmlns:w="{w}"><w:style w:type="paragraph" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="BodyInset"><w:name w:val="Body inset"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:left="567" w:right="567" w:firstLine="283"/><w:spacing w:before="160" w:after="240"/><w:tabs><w:tab w:val="center" w:pos="1984"/></w:tabs></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Hanging"><w:name w:val="Hanging"/><w:basedOn w:val="BodyInset"/><w:pPr><w:ind w:left="1361" w:right="340" w:hanging="340"/><w:tabs><w:tab w:val="clear" w:pos="1984"/><w:tab w:val="decimal" w:pos="2268"/></w:tabs></w:pPr></w:style></w:styles>')
  z.writestr("word/document.xml",f'<w:document xmlns:w="{w}"><w:body><w:p><w:pPr><w:pStyle w:val="BodyInset"/><w:ind w:left="907" w:right="680" w:hanging="227"/></w:pPr><w:r><w:t>'+('Style indents and tabulation with direct overrides. '*5)+f'</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="BodyInset"/><w:jc w:val="center"/></w:pPr><w:r><w:t>Second paragraph using the same style must remain unchanged.</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Hanging"/></w:pPr><w:r><w:t>Hanging paragraph with a different tab stop.</w:t></w:r></w:p><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Το περιβάλλον στην Βίλα Βέλια</w:t></w:r></w:p><w:p><w:r><w:t>Left aligned body.</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>')

 env={**os.environ,"LANGUAGE":"en","GDK_BACKEND":"x11","GTK_USE_PORTAL":"0"}
 for name in ("XDG_CONFIG_HOME","XDG_DATA_HOME","XDG_CACHE_HOME","IMPRESS_RECOVERY_DIR"):env[name]=str(tmp/name)
 wm=subprocess.Popen(["xfwm4","--compositor=off"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
 log=(out/"gui.log").open("w");app=subprocess.Popen([exe,doc],env=env,stdout=log,stderr=subprocess.STDOUT)
 def shot(name):ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save(out/name)
 def values():
  with zipfile.ZipFile(doc) as z:root=ET.fromstring(z.read("word/document.xml"))
  pr=root.find('.//{'+w+'}body/{'+w+'}p/{'+w+'}pPr/{'+w+'}ind')
  return {} if pr is None else {k.split('}')[-1]:int(v) for k,v in pr.attrib.items()}
 def save(expect):
  key("ctrl+s");end=time.monotonic()+15
  while time.monotonic()<end:
   try:
    v=values()
    if all(abs(v.get(k,0)-target)<=1 for k,target in expect.items()):return
   except (zipfile.BadZipFile,ET.ParseError):pass
   time.sleep(.2)
  shot("failure.png");raise AssertionError((v,expect))
 def drag(start,end):
  x("mousemove",*start,"mousedown",1);time.sleep(.15)
  x("mousemove",*end);time.sleep(.3);x("mouseup",1);time.sleep(.5)
 try:
  end=time.monotonic()+30
  while time.monotonic()<end:
   r=subprocess.run(["xdotool","search","--onlyvisible","--class","^Impress$"],capture_output=True,text=True)
   if r.returncode==0 and r.stdout.strip():x("windowactivate","--sync",r.stdout.splitlines()[-1]);break
   time.sleep(.2)
  key("alt+F10");time.sleep(3)
  x("mousemove",1100,810,"click",1);key("ctrl+Home")
  shot("initial.png")
  # 2x display: page text origin x=1019; mm=7.559 view pixels.
  # Original direct indents: left16/right12/hanging4, inherited center tab35.
  drag((1140,508),(1170,508));save({"left":1134,"right":680,"hanging":227});shot("moved-left.png")
  drag((1140,479),(1155,479));save({"left":1134,"right":680,"hanging":113});shot("moved-first-line.png")
  drag((1284,510),(1359,510));key("ctrl+s");time.sleep(2);shot("moved-tab.png")
  with zipfile.ZipFile(doc) as z:
   root=ET.fromstring(z.read("word/document.xml"));styles=ET.fromstring(z.read("word/styles.xml"))
  paragraphs=root.findall('.//{'+w+'}body/{'+w+'}p')
  assert paragraphs[1].find('./{'+w+'}pPr/{'+w+'}ind') is None
  assert paragraphs[1].find('./{'+w+'}pPr/{'+w+'}tabs') is None
  stop=next(t for t in paragraphs[0].findall('./{'+w+'}pPr/{'+w+'}tabs/{'+w+'}tab') if t.attrib.get('{'+w+'}val')!='clear')
  assert abs(int(stop.attrib['{'+w+'}pos'])-2551)<=1,ET.tostring(stop)
  style=next(s for s in styles if s.attrib.get('{'+w+'}styleId')=='BodyInset')
  assert int(style.find('./{'+w+'}pPr/{'+w+'}ind').attrib['{'+w+'}left'])==567
  assert int(style.find('./{'+w+'}pPr/{'+w+'}tabs/{'+w+'}tab').attrib['{'+w+'}pos'])==1984
  key("ctrl+z","ctrl+z","ctrl+z");save({"left":907,"right":680,"hanging":227});shot("undo-restored.png")
  key("ctrl+y","ctrl+y","ctrl+y");save({"left":1134,"right":680,"hanging":113});time.sleep(1)
  def arrow_centres(image,y):
   edges=[]
   for dark,pixels in groupby(range(975,2250),lambda x: max(image.getpixel((x,y)))<100):
    band=list(pixels)
    if dark and len(band)>=18: edges.append(round((band[0]+band[-1])/2))
   return edges
  def text_rows(image):
   mask=image.crop((980,755,2250,1600)).getchannel('B').point(lambda c:255 if c<125 else 0)
   rows=[]
   for occupied,ys in groupby(range(mask.height),lambda y:mask.crop((0,y,mask.width,y+1)).histogram()[255] >= 5):
    ys=list(ys)
    if occupied and ys[-1]-ys[0]>=8:
     box=mask.crop((0,ys[0],mask.width,ys[-1]+1)).getbbox()
     rows.append((980+box[0],980+box[2]-1,755+ys[0],755+ys[-1]))
   return rows
  def check_arrows(label,indices,hanging=False):
   image=ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert("RGB")
   image.save(out/(label+".png"))
   rows=[text_rows(image)[i] for i in indices]
   first=rows[0][0]
   left=min(row[0] for row in (rows[1:] if hanging and len(rows)>1 else rows))
   right=max(row[1] for row in rows)
   lower=arrow_centres(image,512);upper=arrow_centres(image,470)
   assert len(lower)==2 and len(upper)==1,(label,lower,upper)
   for actual,expected in zip([*lower,*upper],[left,right,first]):
    assert abs(actual-expected)<=2,(label,actual,expected,rows)
   draw=ImageDraw.Draw(image)
   for x0 in lower:draw.line((x0,515,x0,rows[-1][3]+5),fill="magenta")
   image.save(out/(label+"-verification.png"))
   print(label, "arrows",lower,"text",[left,right],flush=True)
   return lower
  def choose(row):
   image=ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert("RGB")
   rows=text_rows(image)
   left,right,top,bottom=rows[row]
   print("Click target",row,(left,right,top,bottom),flush=True)
   x("mousemove",(left+right)//2,(top+bottom)//2,"click",1);time.sleep(.5)
  choose(4);check_arrows("clicked-centered-paragraph",[4])
  choose(5);check_arrows("clicked-hanging-paragraph",[5])
  choose(0);check_arrows("clicked-first-paragraph",range(4),True)
  choose(6);before=check_arrows("centered-title",[6])
  for side,delta in [(0,-30),(1,30)]:
   drag((before[side],508),(before[side]+delta,508))
   moved=check_arrows("title-outward-"+str(side),[6])
   assert abs(moved[side]-before[side]-delta)<=2,(side,moved,before)
   drag((moved[side],508),(moved[side]-delta,508))
   restored=check_arrows("title-restored-"+str(side),[6])
   assert all(abs(a-b)<=2 for a,b in zip(restored,before))
  choose(7);body=check_arrows("zero-indent-body",[7])
  assert before!=body
  choose(6);key("End");x("type"," extended");key("Left");time.sleep(.8)
  after=check_arrows("edited-centered-title",[6])
  assert after[0]<before[0] and after[1]>before[1]
  print("PASS: both arrows follow rendered paragraph edges on click and edit; indent/tab changes stay local and undo/redo.",flush=True)

 finally:
  app.terminate();app.wait(timeout=10);wm.terminate();wm.wait(timeout=10);log.close()
