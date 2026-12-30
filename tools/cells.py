# Снимки .cells от examples/shots.rs в png: python tools/cells.py ПАПКА/*.cells
from PIL import Image, ImageDraw, ImageFont
import sys,glob
F=ImageFont.truetype('C:/Windows/Fonts/consola.ttf',18)
for n in (sys.argv[1:] or glob.glob('*.cells')):
    L=open(n if n.endswith('.cells') else n+'.cells').read().split('\n'); w,h=map(int,L[0].split())
    im=Image.new('RGB',(w*10,h*20)); d=ImageDraw.Draw(im)
    for i in range(w*h):
        c,b,*r=map(int,L[1+i].split()); x,y=i%w*10,i//w*20; fg,bg=tuple(r[:3]),tuple(r[3:])
        d.rectangle([x,y,x+9,y+19],fill=bg)
        if c==32: continue
        if b>=0:
            for k in range(8):
                if b>>k&1: d.rectangle([x+k%2*5,y+k//2*5,x+k%2*5+4,y+k//2*5+4],fill=fg)
        else: d.text((x,y),chr(c),font=F,fill=fg)
    im.save(n.replace('.cells','')+'_scr.png')
