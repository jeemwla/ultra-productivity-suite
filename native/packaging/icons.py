"""Generate the local Ultra Windows icon family. Requires Pillow, no web services."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageColor

ROOT = Path(__file__).resolve().parent / 'icons'
ROOT.mkdir(exist_ok=True)
COLORS = {'suite': ('#155ad6','#694be3'), 'sentinel': ('#007e90','#1046a4'),
          'dock': ('#6559ea','#36268e'), 'alarm': ('#ff6054','#bc1345'), 'insights': ('#138671','#074a68')}


def make(name, dev):
    n = 512
    start, end = [ImageColor.getrgb(v) for v in COLORS[name]]
    tile = Image.new('RGBA', (n,n))
    mask = Image.new('L',tile.size)
    ImageDraw.Draw(mask).rounded_rectangle((20,20,492,492),114,fill=255)
    for y in range(n):
        p = y/(n-1)
        tile.paste(tuple(round(a*(1-p)+b*p) for a,b in zip(start,end)),(0,y,n,y+1))
    tile.putalpha(mask)
    d=ImageDraw.Draw(tile)
    white='#ffffff'; pale='#9ff4ff'
    def line(points,width,color=white):
        d.line(points,color,width,joint='curve')
        for x,y in points:
            r=width//2
            d.ellipse((x-r,y-r,x+r,y+r),color)
    if name=='suite':
        d.arc((128,132,384,388),0,180,white,60)
        for x in [128,324]: d.rounded_rectangle((x,120,x+60,270),30,white)
        d.rounded_rectangle((226,122,286,275),30,pale)
    elif name=='dock':
        for x,y,c in [(117,117,white),(277,117,pale),(117,277,white),(277,277,white)]:
            d.rounded_rectangle((x,y,x+118,y+118),30,c)
    elif name=='sentinel':
        line([(136,298),(136,146),(256,107),(376,146),(376,298),(338,352),(256,406),(174,352),(136,298)],30)
        line([(99,253),(203,253),(238,194),(282,310),(312,253),(413,253)],26,pale)
    elif name=='alarm':
        d.ellipse((126,144,386,404),outline=white,width=38)
        line([(256,211),(256,278),(305,306)],28)
        line([(107,168),(170,114)],35);line([(342,114),(405,168)],35)
    else:
        for i,h in enumerate([110,210,155,270]):
            d.rounded_rectangle((110+i*80,390-h,161+i*80,390),21,pale if i==3 else white)
    if dev:
        d.ellipse((326,326,505,505),'#121c34',outline='#aef5ff',width=12)
        for x,s in [(393,-1),(440,1)]:line([(x,387),(x+22*s,415),(x,443)],13,pale)
    img=tile.resize((256,256),Image.Resampling.LANCZOS)
    img.save(ROOT / (name+('-dev' if dev else '')+'.ico'),sizes=[(i,i) for i in (16,20,24,32,40,48,64,96,128,256)])
    return img


if __name__=='__main__':
    for dev in [False,True]:
        for key in COLORS:make(key,dev)
