"""Лист всех обликов с номерами: art/src → art/variants.png."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
R=str(Path(__file__).parent.parent)+'/'; S=380; G=14; T=54; F=lambda n:ImageFont.truetype('C:/Windows/Fonts/segoeuib.ttf',n)
who=[('magos','Кассиан'),('iris','Ирида'),('skull','КИР-0'),('heretek','Мальвекс')]
im=Image.new('RGB',(4*S+5*G,4*(S+T)+G),(14,18,22)); d=ImageDraw.Draw(im)
for r,(n,ru) in enumerate(who):
    y=r*(S+T); d.text((G,y+10),ru,font=F(28),fill=(120,230,150))
    for c in range(4):
        x=G+c*(S+G); im.paste(Image.open(f'{R}art/src/{n}-{c+1}.png').convert('RGB').resize((S,S),Image.Resampling.LANCZOS),(x,y+T))
        d.rectangle((x,y+T,x+50,y+T+50),fill=(14,18,22)); d.text((x+17,y+T+4),str(c+1),font=F(32),fill=(255,210,90))
im.save(R+'art/variants.png')
