"""Derive Windows/browser logo containers from the Usagi master on the
graphite tile (crates/gui/assets/logo/udm-graphite-1024.png, written by
tools/make_tray_bin.py): icon.ico, icon.png / icon-256.png (window icon,
toast, README) and the extension icons. The tray uses tray.bin instead."""
from pathlib import Path
from PIL import Image
import struct,io

root=Path(__file__).resolve().parent.parent
assets=root/'crates/gui/assets'
master=Image.open(assets/'logo/udm-graphite-1024.png').convert('RGBA')
def clean(im):
    original=im.copy()
    pixels=im.load()
    for y in range(im.height):
        for x in range(im.width):
            r,g,b,a=pixels[x,y]
            if a==0: pixels[x,y]=(0,0,0,0)
            elif a<255 and (r+g+b)/3>220:
                outer=x==0 or y==0 or x==im.width-1 or y==im.height-1 or any(
                    original.getpixel((nx,ny))[3]==0
                    for nx,ny in [(x-1,y),(x+1,y),(x,y-1),(x,y+1)]
                    if 0<=nx<im.width and 0<=ny<im.height)
                if outer:
                    # Lanczos ringing can whiten very faint exterior samples.
                    # Keep coverage, borrowing the nearest colored tile sample.
                    candidates=[]
                    for ny in range(max(0,y-8),min(im.height,y+9)):
                        for nx in range(max(0,x-8),min(im.width,x+9)):
                            nr,ng,nb,na=original.getpixel((nx,ny))
                            if na>127 and (nr+ng+nb)/3<=220:
                                candidates.append(((nx-x)**2+(ny-y)**2,(nr,ng,nb)))
                    if candidates:
                        pixels[x,y]=(*min(candidates)[1],a)
                    else:
                        factor=220/((r+g+b)/3)
                        pixels[x,y]=(int(r*factor),int(g*factor),int(b*factor),a)
    return im
def size(n):return clean(master.resize((n,n),Image.Resampling.LANCZOS))
def ico(path,sizes):
    frames=[];entries=[];offset=6+16*len(sizes)
    for n in sizes:
        buf=io.BytesIO();size(n).save(buf,format='PNG');data=buf.getvalue()
        entries.append(struct.pack('<BBBBHHII', n if n<256 else 0, n if n<256 else 0,0,0,1,32,len(data),offset))
        frames.append(data);offset+=len(data)
    path.write_bytes(struct.pack('<HHH',0,1,len(sizes))+b''.join(entries)+b''.join(frames))
ico(assets/'icon.ico',[16,20,24,32,40,48,64,128,256])
for n in [16,32,48,64,128]:size(n).save(root/f'extension/icons/icon{n}.png')
for name in ['icon.png','icon-256.png']:size(256).save(assets/name)
print('Regenerated app ICO, icon.png, icon-256.png and extension 16-128 from logo/udm-graphite-1024.png')
