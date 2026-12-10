"""Exterior profile, locating lip, and printable split joints."""

from math import sqrt
import cadquery as cq
from cadquery import Vector
from .dimensions import (
    BASE_H,
    EPS,
    GLUE_END_CLEARANCE,
    GLUE_KEY_OVERLAP,
    GLUE_KEY_THICKNESS,
    GLUE_KEY_WIDTH,
    GLUE_SIDE_CLEARANCE,
    LID_H,
    R,
    REAR_CORNER,
    REAR_DEPTH,
)
from .geometry import box


def shell_wire(inset=0.0):
    # A semicircular front meets straight sides and tangent, rounded rear shoulders.
    radius = R-inset
    center_x = R-REAR_CORNER
    center_y = -REAR_DEPTH+REAR_CORNER
    corner = REAR_CORNER-inset
    diagonal = corner/sqrt(2)
    return (cq.Workplane("XY").moveTo(radius,0)
            .threePointArc((0,radius),(-radius,0))
            .lineTo(-radius,center_y)
            .threePointArc((-center_x-diagonal,center_y-diagonal),
                           (-center_x,-REAR_DEPTH+inset))
            .lineTo(center_x,-REAR_DEPTH+inset)
            .threePointArc((center_x+diagonal,center_y-diagonal),(radius,center_y))
            .close().val())


def shell_profile(height, z=0, inset=0):
    return cq.Solid.extrudeLinear(shell_wire(inset),[],Vector(0,0,height)).translate((0,0,z))


def ring(r, inner, h, z):
    return shell_profile(h,z,R-r).cut(shell_profile(h+0.2,z-0.1,R-inner))


def split_shell(part, floor_thickness, key_positions):
    # Print the front and rear separately, then slide along Y to seat the keys.
    rear_region=box(220,120,160,0,-60,-50)
    front_region=box(220,110,160,0,55,-50)
    front,rear=part.intersect(front_region),part.intersect(rear_region)
    key_z=(floor_thickness-GLUE_KEY_THICKNESS)/2
    for x in key_positions:
        key=box(GLUE_KEY_WIDTH,GLUE_KEY_OVERLAP+0.6,GLUE_KEY_THICKNESS,
                x,(0.6-GLUE_KEY_OVERLAP)/2,key_z)
        pocket=box(GLUE_KEY_WIDTH+2*GLUE_SIDE_CLEARANCE,
                   GLUE_KEY_OVERLAP+GLUE_END_CLEARANCE+EPS,
                   GLUE_KEY_THICKNESS+2*GLUE_SIDE_CLEARANCE,x,
                   (EPS-GLUE_KEY_OVERLAP-GLUE_END_CLEARANCE)/2,key_z-GLUE_SIDE_CLEARANCE)
        assert abs(key.intersect(front).Volume() -
                   GLUE_KEY_WIDTH*GLUE_KEY_THICKNESS*0.6) < 0.01
        assert rear.intersect(pocket).Volume() > key.Volume()
        front=front.fuse(key)
        rear=rear.cut(pocket)
    front,rear=front.clean(),rear.clean()
    assert front.intersect(rear).Volume()<0.01
    return front,rear


def assembled_lid(shape):
    return shape.rotate((0,0,0),(1,0,0),180).translate((0,0,BASE_H+LID_H))


def install_lid(part):
    return assembled_lid(part.mirror("XZ"))
