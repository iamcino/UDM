"""Rasterize pinned standard geometry locally; never used by runtime builds."""
from pathlib import Path
from PIL import Image
from playwright.sync_api import sync_playwright
import json,base64,re,io
root=Path(__file__).resolve().parent.parent
src=root/'crates/gui/assets/glyphs/sources';out=src.parent;out.mkdir(exist_ok=True)
m=json.loads((src/'manifest.json').read_text(encoding='utf-8'))
palette={
'blue':('#2563eb','#22d3ee'), 'cyan':('#0891b2','#60a5fa'), 'green':('#16a34a','#71edbb'),
'amber':('#f59e0b','#ffdd66'), 'red':('#e83d52','#fb923c'), 'violet':('#8b5cf6','#f472b6'),
'pink':('#db2777','#c084fc'), 'orange':('#f97316','#fbbf24')}
def clean(img):
 img=img.convert('RGBA');pix=img.load();w,h=img.size
 for y in range(h):
  for x in range(w):
   r,g,b,a=pix[x,y]
   if a==0:pix[x,y]=(0,0,0,0)
   elif a<255 and (r+g+b)//3>220:
    # Remove white edge mattes without touching opaque white icon content.
    if x==0 or y==0 or x+1==w or y+1==h or any(pix[nx,ny][3]==0 for nx,ny in [(max(0,x-1),y),(min(w-1,x+1),y),(x,max(0,y-1)),(x,min(h-1,y+1))]):
     factor=220/((r+g+b)/3);pix[x,y]=(int(r*factor),int(g*factor),int(b*factor),a)
 return img
with sync_playwright() as p:
 browser=p.chromium.launch(executable_path='C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless=True)
 context=browser.new_context(viewport={'width':96,'height':96},device_scale_factor=1,offline=True)
 page=context.new_page()
 for name,meta in m['assets'].items():
  svg=(src/(name+'.svg')).read_text(encoding='utf-8')
  if meta['style']=='filled':
   a,b=palette[meta['hue']]
   # Keep genuine Fluent geometry; add the final-set two-ink glass gradient.
   gradient=f'<defs><linearGradient id="udm-ink" x1="0" y1="0" x2="1" y2="1"><stop stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs>'
   svg=re.sub(r'(<svg[^>]*>)',r'\1'+gradient,svg,count=1)
   svg=re.sub(r'fill="(?:#212121|currentColor|black|#000000)"','fill="url(#udm-ink)"',svg)
  uri='data:image/svg+xml;base64,'+base64.b64encode(svg.encode()).decode()
  page.set_content(f'<style>html,body{{margin:0;width:96px;height:96px;background:transparent}}img{{width:96px;height:96px;display:block}}</style><img src="{uri}">')
  page.locator('img').evaluate('(e)=>e.decode()')
  raw=page.screenshot(omit_background=True,animations='disabled')
  clean(Image.open(io.BytesIO(raw))).save(out/(name+'.png'))
  print('rendered '+name,flush=True)
 browser.close()
