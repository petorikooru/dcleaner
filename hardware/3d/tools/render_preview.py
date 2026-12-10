"""Render the CAD preview from the exported model."""

from argparse import ArgumentParser
from pathlib import Path
from math import asin, degrees
import cadquery as cq
import numpy as np
from PIL import Image,ImageDraw,ImageFont

def read(root, name):
    return cq.importers.importStep(str(root/f'{name}.step')).val()
def render(parts,position,focus,up,zoom):
    width,height=640,440
    frame=np.full((height,width,3),[238,243,250],dtype=np.uint8)
    depth=np.full((height,width),-np.inf)
    forward=np.subtract(position,focus).astype(float)
    forward/=np.linalg.norm(forward)
    right=np.cross(up,forward)
    right/=np.linalg.norm(right)
    vertical=np.cross(forward,right)
    matrix=np.array([right,-vertical,forward])
    light=forward*.65-right*.35+vertical*.65
    light/=np.linalg.norm(light)
    scale=height/(2*zoom)
    for shape,color in parts:
        verts,faces=shape.tessellate(.14,.14)
        verts=np.array([v.toTuple() for v in verts])
        proj=(verts-focus)@matrix.T
        proj[:,:2]=proj[:,:2]*scale+[width/2,height/2]
        for idx in faces:
            a,b,c=proj[list(idx)]
            low_x,low_y=np.maximum(np.floor(np.minimum(np.minimum(a,b),c)[:2]).astype(int),0)
            hi_x,hi_y=np.minimum(np.ceil(np.maximum(np.maximum(a,b),c)[:2]).astype(int),[width-1,height-1])
            if hi_x<low_x or hi_y<low_y:
                continue
            ab,ac=b-a,c-a
            denom=ab[0]*ac[1]-ab[1]*ac[0]
            if abs(denom)<1e-10:
                continue
            yy,xx=np.ogrid[low_y:hi_y+1,low_x:hi_x+1]
            dx,dy=xx+.5-a[0],yy+.5-a[1]
            u=(dx*ac[1]-dy*ac[0])/denom
            v=(dy*ab[0]-dx*ab[1])/denom
            z=a[2]+u*ab[2]+v*ac[2]
            region=depth[low_y:hi_y+1,low_x:hi_x+1]
            mask=(u>=0)&(v>=0)&(u+v<=1)&(z>region)
            if mask.any():
                region[mask]=z[mask]
                va,vb,vc=verts[list(idx)]
                normal=np.cross(vb-va,vc-va)
                shade=.36+.64*max(0,normal@light/np.linalg.norm(normal))
                frame[low_y:hi_y+1,low_x:hi_x+1][mask]=np.array(color)*shade*255
    return Image.fromarray(frame)


def run(root):
    base_front=read(root, 'base_front')
    base_rear=read(root, 'base_rear')
    top_front=read(root, 'top_base_front').rotate((0,0,0),(1,0,0),180).translate((0,0,73))
    top_rear=read(root, 'top_base_rear').rotate((0,0,0),(1,0,0),180).translate((0,0,73))
    hatch=read(root, 'dust_hatch').translate((0,65,69.4))
    ivory=(.88,.88,.82)
    graphite=(.31,.37,.41)
    teal=(.36,.67,.66)
    assembly=[(base_front,ivory),(base_rear,ivory),
              (top_front,ivory),(top_rear,ivory),(hatch,teal)]
    sample_led=cq.Solid.makeSphere(2.5,cq.Vector(0,99.0,46),cq.Vector(0,1,0),-90,90)
    lit_assembly=assembly+[
        (sample_led.rotate((0,0,0),(0,0,1),side*degrees(asin(.30))),(1,.59,.16))
        for side in (-1,1)]
    wheel_models=[(cq.Solid.makeCylinder(33,27,cq.Vector(side*79-13.5,10,24.5),
        cq.Vector(1,0,0)),(.24,.26,.28)) for side in (-1,1)]
    lift_bracket=read(root, 'lift_switch_bracket').translate((0,0,-2.2))
    views=[
      ('Front three-quarter with wheels',lit_assembly+wheel_models,(165,280,185),(0,-4,35),(0,0,1),105),
      ('Underside near the caster slots',[(base_rear,ivory),(lift_bracket,teal)],(74,-110,-135),(38,-70,0),(0,1,0),46),
      ('Rear base interior with adjustable bracket',[(base_rear,ivory),(lift_bracket,teal)],(110,140,230),(16,-53,12),(0,0,1),89),
      ('Split shell and keyed seam',[(base_front.translate((0,15,0)),graphite),
        (base_rear.translate((0,-15,0)),graphite),
        (top_front.translate((0,15,22)),ivory),(top_rear.translate((0,-15,22)),ivory)],
       (105,-155,250),(0,-6,46),(0,0,1),130)]
    canvas=Image.new('RGB',(1280,960),'white')
    draw=ImageDraw.Draw(canvas)
    font=ImageFont.load_default(size=20)
    for i,(label,*params) in enumerate(views):
        x,y=(i%2)*640,(i//2)*480
        canvas.paste(render(*params),(x,y+35))
        draw.text((x+18,y+7),label,fill='#1b354d',font=font)
    canvas.save(root/'design_preview.png')


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("directory", nargs="?", type=Path, default=Path("exports"))
    run(parser.parse_args().directory)
