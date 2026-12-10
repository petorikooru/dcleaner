"""Dust bin, hatch, filter, plenum and exhaust parts."""

import cadquery as cq
from cadquery import Vector
from .dimensions import (
    BIN_H,
    BIN_L,
    BIN_W,
    BIN_Z,
    BLOWER_L,
    BLOWER_POST_Y,
    BLOWER_RAIL_L,
    BLOWER_RAIL_W,
    BLOWER_RAIL_X,
    BLOWER_Y,
    BLOWER_Z,
    DUCT_H,
    DUCT_L,
    DUCT_W,
    DUCT_Y,
    DUCT_Z,
    EXHAUST_GASKET_GAP,
    EXHAUST_H,
    EXHAUST_H_CLEAR,
    EXHAUST_W,
    EXHAUST_W_CLEAR,
    EXHAUST_X,
    EXHAUST_Z,
    FILTER_H,
    FILTER_W,
    FILTER_Z,
    FLOOR,
    HATCH_Y,
    INLET_D,
    PLENUM_FASTENER_Y,
    PORT_H,
    PORT_W,
    PORT_Z,
    REAR_DEPTH,
    T,
)
from .geometry import box, cylinder


def hatch():
    # Print locating plug down. Plate flange is 3 mm per side.
    plate=box(67.2,45.2,2.0,0,0,2.0)
    plug=box(61.2,39.2,2.0)
    grip=box(24,6,4,0,0,4.0)
    return plug.fuse(plate,grip).clean()


def dust_bin():
    """Open top bin, printed upright, with bottom intake and rear filtered port."""
    z=BIN_Z
    part=box(BIN_W,BIN_L,BIN_H,0,HATCH_Y,z)
    part=part.cut(box(BIN_W-2*T,BIN_L-2*T,BIN_H,0,HATCH_Y,z+T))
    # Intake chimney reduces debris falling out during removal.
    part=part.fuse(box(50,20,15,0,63,z+T))
    part=part.cut(box(46,16,18,0,63,z-0.2))
    part=part.cut(box(PORT_W,6,PORT_H,0,46,PORT_Z))
    # Filter frame slides vertically between four guides at the rear wall.
    for x in (-26.8,26.8):
        for y in (48.4,53.4):
            part=part.fuse(box(2.2,2.2,FILTER_H+1,x,y,FILTER_Z-1))
    # Finger grip on front interior wall.
    part=part.fuse(box(26,5,3,0,80.5,z+BIN_H-5.5))
    return part.clean()


def filter_frame():
    """Support for replaceable filter media; secure media with suitable adhesive/gasket."""
    part=box(FILTER_W,2.4,FILTER_H,0,50.9,FILTER_Z)
    return part.cut(box(PORT_W,4,PORT_H,0,50.9,PORT_Z)).clean()


def plenum():
    """Upward blower intake to front bin. Top cover is separately printable."""
    p=box(DUCT_W,DUCT_L,DUCT_H,0,DUCT_Y,DUCT_Z)
    p=p.cut(box(DUCT_W-2*T,DUCT_L-2*T,DUCT_H,0,DUCT_Y,DUCT_Z+T))
    p=p.cut(cylinder(INLET_D/2,T+0.4,0,BLOWER_Y,DUCT_Z-0.2))
    p=p.cut(box(PORT_W,6,PORT_H,0,45,PORT_Z))
    for x in (-25,25):
        for y in PLENUM_FASTENER_Y:
            p=p.fuse(cylinder(3.5,DUCT_H-T,x,y,DUCT_Z+T))
            p=p.cut(cylinder(1.25,6,x,y,DUCT_Z+DUCT_H-6))
    return p.clean()


def plenum_cover():
    cover_z = DUCT_Z+DUCT_H
    clearance_radius, head_radius = 1.7, 3.0
    countersink_depth = head_radius-clearance_radius  # 90-degree flat-head screw
    p=box(DUCT_W,DUCT_L,T,0,DUCT_Y,cover_z)
    for x in (-25,25):
        for y in PLENUM_FASTENER_Y:
            pilot=cylinder(clearance_radius,T+0.4,x,y,cover_z-0.2)
            countersink=cq.Solid.makeCone(clearance_radius,head_radius+0.02,
                countersink_depth+0.02,Vector(x,y,cover_z+T-countersink_depth))
            p=p.cut(pilot,countersink)
    return p.clean()


def exhaust_opening():
    width=EXHAUST_W+EXHAUST_W_CLEAR+2*T+1
    height=EXHAUST_H+EXHAUST_H_CLEAR+2*T+1
    return box(width,24,height,EXHAUST_X,-REAR_DEPTH,EXHAUST_Z-T-0.5)


def exhaust_duct():
    """Sealed rectangular side-exhaust path from blower to rear wall."""
    duct_front = BLOWER_Y-BLOWER_L/2-EXHAUST_GASKET_GAP
    duct_length = duct_front+REAR_DEPTH
    duct_center = (duct_front-REAR_DEPTH)/2
    width = EXHAUST_W+EXHAUST_W_CLEAR
    height = EXHAUST_H+EXHAUST_H_CLEAR
    p=box(width+2*T,duct_length,height+2*T,EXHAUST_X,duct_center,EXHAUST_Z-T)
    return p.cut(box(width,duct_length+0.2,height,EXHAUST_X,duct_center,EXHAUST_Z)).clean()


def add_blower_mounts(part):
    # Low cradle pads under the blower, with two strap routes outside the battery.
    for sign in (-1,1):
        x=sign*BLOWER_RAIL_X
        for y in BLOWER_POST_Y:
            part=part.fuse(box(BLOWER_RAIL_W,8,BLOWER_Z-3-FLOOR,x,y,FLOOR))
        part=part.fuse(box(BLOWER_RAIL_W,BLOWER_RAIL_L,3,x,BLOWER_Y,BLOWER_Z-3))
        for y in (-29.0,11.0):
            part=part.cut(box(2,5,3.4,x,y,BLOWER_Z-3.2))
    return part
