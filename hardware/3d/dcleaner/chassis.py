"""Lower chassis and upper shell."""

import cadquery as cq
from cadquery import Vector
from .airflow import add_blower_mounts, exhaust_opening
from .dimensions import (
    AXLE_Z,
    BASE_H,
    BIN_Z,
    BOLT_POSITIONS,
    BOSS_DIAMETER,
    EPS,
    FLOOR,
    FLOOR_BEVEL,
    HATCH_Y,
    INSERT_BORE,
    INSERT_LENGTH,
    INSERT_PILOT_EXTRA,
    LED_EYE_Z,
    LED_HOLE_D,
    LID_H,
    LIP_H,
    LIP_INNER,
    LIP_OUTER,
    PCB_GERBER_HOLES,
    PCB_GERBER_REAR_Y,
    PCB_THICKNESS,
    PCB_Z,
    R,
    REAR_DEPTH,
    RESET_GERBER_X,
    RESET_H,
    RESET_W,
    RESET_Z_OFFSET,
    ROCKER_H,
    ROCKER_W,
    ROCKER_X,
    ROCKER_Z,
    ROOF,
    ROOF_BEVEL,
    SOCKET_HEIGHT,
    USB_GERBER_X,
    USB_H,
    USB_PORT_Z_OFFSET,
    USB_W,
    WALL,
)
from .drive import (
    add_caster_slots,
    add_gearbox_mounts,
    axle_pass_cuts,
    wheel_arch_cuts,
    wheel_liner_blanks,
)
from .electronics import add_battery_cradle, eye_position, gerber_to_base, pd_inlet_mount
from .geometry import box, capsule_slot, cylinder, panel_opening
from .lift_switch import lift_base_cuts
from .profile import ring, shell_profile, shell_wire


def base():
    edge=cq.Solid.makeLoft([shell_wire(FLOOR_BEVEL),
                           shell_wire().translate((0,0,FLOOR_BEVEL))],True)
    part=edge.fuse(shell_profile(FLOOR-FLOOR_BEVEL,FLOOR_BEVEL),
                   ring(R,R-WALL,BASE_H-FLOOR,FLOOR))
    outer=edge.fuse(shell_profile(BASE_H-FLOOR_BEVEL,FLOOR_BEVEL))
    part=part.fuse(*wheel_liner_blanks(outer,AXLE_Z))
    part=part.fuse(ring(R,LIP_INNER,2,BASE_H-2))
    part=part.fuse(ring(LIP_OUTER,LIP_INNER,LIP_H,BASE_H))
    # M3 pilot posts, base solid floor remains below screw pilot.
    for x,y in BOLT_POSITIONS:
        part=part.fuse(cylinder(5.3,BASE_H-FLOOR,x,y,FLOOR))
        part=part.cut(cylinder(1.25,11.5,x,y,BASE_H-11))
    part = add_gearbox_mounts(part)
    part = add_battery_cradle(part)
    part = add_blower_mounts(part)
    part = add_caster_slots(part)
    part = add_front_mounts(part)
    return finish_base(part)


def lid():
    # Broad bevel around the roof, tangent around both rear corners.
    edge=cq.Solid.makeLoft([shell_wire(ROOF_BEVEL),
                           shell_wire().translate((0,0,ROOF_BEVEL))],True)
    outer=edge.fuse(shell_profile(LID_H-ROOF_BEVEL,z=ROOF_BEVEL))
    part=outer.cut(shell_profile(LID_H-ROOF+0.2,z=ROOF,inset=WALL))
    # Relieve the liner for the base's existing locating lip.
    lip_gap=ring(LIP_OUTER+0.1,LIP_INNER-0.15,LIP_H+0.2,BASE_H-0.1)
    lip_gap=lip_gap.mirror("XY").translate((0,0,BASE_H+LID_H))
    axle_z=BASE_H+LID_H-AXLE_Z
    liners=[blank.cut(lip_gap) for blank in wheel_liner_blanks(outer,axle_z)]
    part=part.fuse(*liners)
    for cut in wheel_arch_cuts(axle_z):
        part=part.cut(cut)
    # Guide tubes connect to top roof and align with base pilot posts.
    for x,y in BOLT_POSITIONS:
        part=part.fuse(cylinder(5.0,LID_H-ROOF,x,y,ROOF))
        part=part.cut(cylinder(1.7,LID_H+0.4,x,y,-0.2))
        part=part.cut(cylinder(3.2,1.8,x,y,-0.1))
    # Retain auxiliary strap pads outside the new PCB bay.
    for x,y,w,l in [(-48,-51,26,26),(48,-51,26,26),
                    (-48,51,22,20),(48,51,22,20)]:
        for dy in (-l/2+4,l/2-4):
            part=part.fuse(box(w-5,5,2.5,x,y+dy,ROOF))
        for dx in (-w/2-2,w/2+2):
            part=capsule_slot(part,x+dx,y,9,3.3,-0.2,ROOF+0.4)
    # Removable dustbox service hatch: shallow recess and through opening.
    part=part.cut(box(68,46,1.6,0,HATCH_Y,0))
    part=part.cut(box(62,40,ROOF+0.4,0,HATCH_Y,-0.2))
    # Electronics vents in side quadrants, away from dustbox opening.
    for sign in (-1,1):
        for y in (-27,-22,-17):
            part=part.cut(box(9,2.5,ROOF+0.4,sign*53,y,-0.2))
    # This opening also relieves the small section of base lip beneath the duct.
    exhaust_cut=exhaust_opening().mirror("XY").translate((0,0,BASE_H+LID_H))
    led_z=BASE_H+LID_H-LED_EYE_Z
    front_axis=Vector(0,-1,0)
    bore=cq.Solid.makeCylinder(LED_HOLE_D/2,WALL+1,
                               Vector(0,R+0.1,led_z),front_axis)
    part=part.cut(exhaust_cut)
    for side in (-1,1):
        part=part.cut(eye_position(bore,side))
    return pd_inlet_mount(part)


def electronic_base():
    part = base()
    pcb_face = PCB_Z+PCB_THICKNESS
    for gx,gy in PCB_GERBER_HOLES:
        x,y=gerber_to_base(gx,gy)
        boss=cylinder(BOSS_DIAMETER/2,PCB_Z-FLOOR+EPS,x,y,FLOOR-EPS)
        bore_depth=INSERT_LENGTH+INSERT_PILOT_EXTRA
        drill=cylinder(INSERT_BORE/2,bore_depth+EPS,x,y,PCB_Z-bore_depth)
        part=part.fuse(boss).cut(drill)
    usb_x,_=gerber_to_base(USB_GERBER_X,PCB_GERBER_REAR_Y)
    reset_x,_=gerber_to_base(RESET_GERBER_X,PCB_GERBER_REAR_Y)
    panel_y = -REAR_DEPTH+WALL/2
    usb=panel_opening(USB_W,USB_H,usb_x,pcb_face+SOCKET_HEIGHT+USB_PORT_Z_OFFSET,
                      panel_y,WALL+2,1.25)
    reset=panel_opening(RESET_W,RESET_H,reset_x,pcb_face+RESET_Z_OFFSET,
                        panel_y,WALL+2,0.65)
    rocker=panel_opening(ROCKER_W,ROCKER_H,ROCKER_X,ROCKER_Z,panel_y,WALL+3)
    return part.cut(usb,reset,rocker).clean()


def add_front_mounts(part):
    # Front intake interface for future measured blower / dust-bin duct.
    # Kept separate from the battery bay; duct not part of this concept.
    part=part.cut(box(46,16,FLOOR+0.4,0,63,-0.2))
    # Four bin feet establish a 1.8 mm compressed-gasket gap.
    for x in (-26,26):
        for y in (50,80):
            part=part.fuse(box(5,5,BIN_Z-FLOOR,x,y,FLOOR))
    # Front ToF universal mounting upright pair. Sensor faces +Y.
    for x in (-15,15):
        part=part.fuse(box(7,8,27,x,90,FLOOR))
        # open vertical adjustment slot through each mounting ear
        cut=box(2.6,12,9,x,90,16)
        part=part.cut(cut)
    return part


def finish_base(part):
    # Sensor beam aperture and wheel clearance openings.
    part=part.cut(box(24,15,14,0,96,15))
    for cut in wheel_arch_cuts(AXLE_Z):
        part=part.cut(cut)
    return part.cut(exhaust_opening(),*axle_pass_cuts(),*lift_base_cuts()).clean()
