"""Wheel arches, wheel liners, axle clearance and motor mounts."""

import cadquery as cq
from cadquery import Vector
from .dimensions import (
    AXLE_PASS_D,
    AXLE_Z,
    FLOOR,
    MOTOR_BODY_L,
    MOTOR_FIT_ALLOWANCE,
    MOTOR_RAIL_TOP,
    MOTOR_STRAP_STATIONS,
    MOTOR_X,
    MOTOR_Y,
    R,
    WHEEL_D,
    WHEEL_LINER_CURVE,
    WHEEL_LINER_WALL,
    WHEEL_SLOT_X,
    WHEEL_Y,
)
from .geometry import box, capsule_slot


def wheel_arch_cuts(axle_z):
    # A common circle carries through both halves for a continuous wheel arch.
    return [cq.Solid.makeCylinder(WHEEL_D/2,R+3-WHEEL_SLOT_X,
                 Vector(sign*WHEEL_SLOT_X,WHEEL_Y,axle_z),Vector(sign,0,0))
            for sign in (-1,1)]


def wheel_liner_blanks(outer, axle_z):
    inner_x = WHEEL_SLOT_X-WHEEL_LINER_WALL
    return [cq.Solid.makeCylinder(WHEEL_D/2+WHEEL_LINER_CURVE,R+1-inner_x,
                 Vector(side*inner_x,WHEEL_Y,axle_z),Vector(side,0,0)).intersect(outer)
            for side in (-1,1)]


def axle_pass_cuts():
    start = WHEEL_SLOT_X-WHEEL_LINER_WALL-0.5
    return [cq.Solid.makeCylinder(AXLE_PASS_D/2,WHEEL_LINER_WALL+1,
                Vector(side*start,WHEEL_Y,AXLE_Z),Vector(side,0,0))
            for side in (-1,1)]


def add_gearbox_mounts(part):
    # Two pairs of adjustable low-profile TT-motor support rails.
    for sign in (-1,1):
        for offset in (-7,7):
            part=part.fuse(box(5,MOTOR_BODY_L+MOTOR_FIT_ALLOWANCE,MOTOR_RAIL_TOP-FLOOR,
                               sign*(MOTOR_X+offset),MOTOR_Y,FLOOR))
        # Two strap routes each side. Slots cut floor only.
        for y in MOTOR_STRAP_STATIONS:
            for x in (MOTOR_X-12,MOTOR_X+11):
                part=capsule_slot(part,sign*x,y,9,2.6,-0.2,FLOOR+0.4)
    return part


def add_caster_slots(part):
    # Four caster mounting slots; actual caster stand-off selected after fit test.
    for x in (-12,12):
        for y in (-78,-66):
            part=capsule_slot(part,x,y,8,3.4,-0.2,FLOOR+0.4)
    return part
