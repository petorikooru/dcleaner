"""General-purpose exact CAD primitives and panel cuts."""

import cadquery as cq
from cadquery import Vector


def box(w, l, h, x=0, y=0, z=0):
    return cq.Solid.makeBox(w, l, h, Vector(x-w/2, y-l/2, z))


def cylinder(r, h, x=0, y=0, z=0):
    return cq.Solid.makeCylinder(r, h, Vector(x,y,z))


def capsule_slot(shape, x,y, length,width,z,depth):
    # long axis Y, rounded ends
    cut=box(width,length-width,depth,x,y,z)
    for s in (-1,1):
        cut=cut.fuse(cylinder(width/2,depth,x,y+s*(length-width)/2,z))
    return shape.cut(cut)


def panel_opening(width, height, center_x, center_z, center_y, depth, radius=0):
    opening = box(width,depth,height,center_x,center_y,center_z-height/2)
    if radius:
        opening = cq.Workplane(obj=opening).edges("|Y").fillet(radius).val()
    return opening


def printable(part):
    return part.translate((0,0,-part.BoundingBox().zmin))
