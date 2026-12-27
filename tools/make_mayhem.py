"""The pictures of Gang Mayhem: the skull in its markers, its sign on the maps,
and the wall of blue light. All drawn here.

    python3 -I tools/make_mayhem.py
"""
from pathlib import Path

from PIL import Image

T = str(Path(__file__).resolve().parent.parent / 'assets' / 'textures') + '/'

# a skull for Gang Mayhem, in the manner of the original's letters
art="""
....#########....
..##ooooooooo##..
.#ooooooooooooo#.
.#ooooooooooooo#.
#ooooooooooooooo#
#ooooooooooooooo#
#oo####ooo####oo#
#oo####ooo####oo#
#oo####ooo####oo#
.#oooooo#oooooo#.
.#ooooo###ooooo#.
..##ooooooooo##..
...#ooooooooo#...
...#o#oo#oo#o#...
...#o#oo#oo#o#...
...#ooooooooo#...
....#########....
""".strip().split('\n')
w,h=len(art[0]),len(art)
assert all(len(r)==w for r in art)
s=Image.new('RGBA',(w,h),(0,0,0,0))
for y,r in enumerate(art):
    for x,c in enumerate(r):
        if c=='#': s.putpixel((x,y),(200,60,0,255))
        if c=='o': s.putpixel((x,y),(255,255,255,255))
big=Image.new('RGBA',(36,36),(0,0,0,0)); big.paste(s.resize((34,34),Image.NEAREST),(1,1)); big.save(T+'mayhem_skull.png',optimize=True)
# the small one for the maps, as big as the original's signs
small=Image.new('RGBA',(13,13),(0,0,0,0))
art2=""".#########...
###########..
###########..
##..###..##..
##..###..##..
#####.#####..
.####.####...
..#######....
..#.#.#.#....
..#.#.#.#....""".split('\n')
def put(dx,dy,col):
    for y,r in enumerate(art2):
        for x,c in enumerate(r):
            if c=='#': small.putpixel((x+dx,y+dy),col)
put(2,2,(0,0,0,255)); put(1,1,(255,120,0,255)); small.save(T+'mayhem_sign.png',optimize=True)
# the wall of light: strong at the bottom, gone at the top
wall=Image.new('RGBA',(64,64))
for y in range(64):
    up=1-y/63
    for x in range(64):
        a=(1-up)**1.6*215
        line=x%16==0 or y%16==15
        if line: a=min(255,a*1.25+22*(1-up))
        c=(70,150,255) if line else (20,int(70+70*(1-up)),255)
        if y>60: c,a=(170,215,255),250
        wall.putpixel((x,y),(*c,int(a)))
wall.save(T+'mayhem_wall.png',optimize=True)
