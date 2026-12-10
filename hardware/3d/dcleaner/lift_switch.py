"""Ground-contact microswitch bracket and base openings."""

import cadquery as cq
from cadquery import Vector
from .dimensions import (
    FLOOR,
    LIFT_BASE_BOLT_D,
    LIFT_BOLT_OFFSET,
    LIFT_BRACKET_T,
    LIFT_SWITCH_PITCH,
    LIFT_SWITCH_SLOT_H,
    LIFT_SWITCH_SLOT_W,
    LIFT_SWITCH_SLOT_Z,
    LIFT_WINDOW_L,
    LIFT_WINDOW_OFFSET,
    LIFT_WINDOW_W,
    LIFT_X,
    LIFT_Y,
)
from .geometry import box, cylinder


def lift_base_cuts():
    pocket=box(LIFT_WINDOW_W,LIFT_WINDOW_L,FLOOR+0.4,
               LIFT_X+LIFT_WINDOW_OFFSET,LIFT_Y,-0.2)
    bolts=[cylinder(LIFT_BASE_BOLT_D/2,FLOOR+0.4,LIFT_X,LIFT_Y+side*LIFT_BOLT_OFFSET,-0.2)
           for side in (-1,1)]
    return [pocket,*bolts]


def lift_switch_bracket():
    # Two M2.5 floor fasteners hold this removable bracket; the M2 switch
    # fasteners follow the vertical slots to set the floor trigger height.
    z_bottom=LIFT_SWITCH_SLOT_Z-LIFT_SWITCH_SLOT_H/2-1.2
    z_top=LIFT_SWITCH_SLOT_Z+LIFT_SWITCH_SLOT_H/2+1.5
    upper=box(LIFT_BRACKET_T,29.8,z_top-FLOOR,LIFT_X,LIFT_Y,FLOOR)
    tongue=box(LIFT_BRACKET_T,LIFT_WINDOW_L-0.6,FLOOR-z_bottom+0.1,LIFT_X,LIFT_Y,z_bottom)
    plate=upper.fuse(tongue)
    for side in (-1,1):
        y=LIFT_Y+side*LIFT_BOLT_OFFSET
        foot=box(7,6.4,2.6,LIFT_X,y,FLOOR)
        hole=cylinder(LIFT_BASE_BOLT_D/2,z_top-z_bottom+0.4,LIFT_X,y,z_bottom-0.2)
        plate=plate.fuse(foot).cut(hole)
    slot_radius=LIFT_SWITCH_SLOT_W/2
    slot_run=LIFT_SWITCH_SLOT_H-LIFT_SWITCH_SLOT_W
    for side in (-1,1):
        y=LIFT_Y+side*LIFT_SWITCH_PITCH/2
        slot=box(LIFT_BRACKET_T+1,LIFT_SWITCH_SLOT_W,slot_run,LIFT_X,y,
                 LIFT_SWITCH_SLOT_Z-slot_run/2)
        for end in (-1,1):
            cap=cq.Solid.makeCylinder(slot_radius,LIFT_BRACKET_T+1,
                Vector(LIFT_X-(LIFT_BRACKET_T+1)/2,y,LIFT_SWITCH_SLOT_Z+end*slot_run/2),
                Vector(1,0,0))
            slot=slot.fuse(cap)
        plate=plate.cut(slot)
    return plate.clean()
