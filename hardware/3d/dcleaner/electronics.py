"""PCB bosses, rear I/O, PD board cradle and front LED alignment."""

from math import asin, degrees
import cadquery as cq
from .dimensions import (
    BASE_H,
    BATTERY_CY,
    BATTERY_END_CLEARANCE,
    BATTERY_SIDE_CLEARANCE,
    BATTERY_STOP_THICKNESS,
    BATTERY_STRAP_STATIONS,
    BATTERY_X,
    BATTERY_Y,
    EPS,
    FLOOR,
    LED_EYE_SPACING,
    LID_H,
    PCB_CORNER,
    PCB_GERBER_CENTER_X,
    PCB_GERBER_HOLES,
    PCB_GERBER_REAR_Y,
    PCB_LENGTH,
    PCB_REAR,
    PCB_THICKNESS,
    PCB_WIDTH,
    PD_BOARD_REAR,
    PD_CHANNEL_PLAY,
    PD_L,
    PD_PCB_T,
    PD_PORT_ABOVE_PCB,
    PD_PORT_H,
    PD_PORT_W,
    PD_PORT_Z,
    PD_W,
    PD_X,
    R,
    REAR_DEPTH,
    ROOF,
    WALL,
)
from .geometry import box, cylinder, panel_opening


def gerber_to_base(x, y):
    return x-PCB_GERBER_CENTER_X, PCB_REAR+y-PCB_GERBER_REAR_Y


def pd_inlet_mount(part):
    """Rear charging inlet and a slide-in cradle defined in lid coordinates."""
    port_z = BASE_H+LID_H-PD_PORT_Z
    face_z = port_z+PD_PORT_ABOVE_PCB
    rail_y = PD_BOARD_REAR+PD_L/2-0.5
    rail_inner = PD_W/2-1.0
    rail_width = 3.6
    slot_width = 1.0+PD_CHANNEL_PLAY/2
    for side in (-1,1):
        rail_x = PD_X+side*(rail_inner+rail_width/2)
        post_x = PD_X+side*(rail_inner+rail_width-1.1)
        rail=box(rail_width,PD_L+1.4,5.6,rail_x,rail_y,face_z-1.7)
        posts=[box(2.2,5,face_z-ROOF,post_x,y,ROOF-0.1) for y in (-103.0,-85.0)]
        slot_x = PD_X+side*(rail_inner+slot_width/2-0.05)
        guide_length=PD_L+1.2
        guide=box(slot_width+0.15,guide_length,PD_PCB_T+PD_CHANNEL_PLAY,
                  slot_x,PD_BOARD_REAR-0.1+guide_length/2,face_z-PD_CHANNEL_PLAY/2)
        tie_slot=box(5,3.0,1.35,rail_x,-83.0,face_z+2.35)
        part=part.fuse(rail,*posts).cut(guide,tie_slot)
    opening=panel_opening(PD_PORT_W,PD_PORT_H,PD_X,port_z,
                          -REAR_DEPTH+WALL/2,WALL+3,1.15)
    return part.cut(opening).clean()


def pcb_model(pcb_back):
    board = box(PCB_WIDTH,PCB_LENGTH,PCB_THICKNESS,0,
                PCB_REAR+PCB_LENGTH/2,pcb_back)
    board = cq.Workplane(obj=board).edges("|Z").fillet(PCB_CORNER).val()
    for gx,gy in PCB_GERBER_HOLES:
        x,y=gerber_to_base(gx,gy)
        board=board.cut(cylinder(1.5,PCB_THICKNESS+2*EPS,x,y,pcb_back-EPS))
    return board


def eye_position(shape, side):
    angle = degrees(asin(LED_EYE_SPACING/(2*R)))
    return shape.rotate((0,0,0),(0,0,1),-side*angle)


def add_battery_cradle(part):
    # Battery cradle: the pad and nonconductive straps are fitted at assembly.
    side_x = BATTERY_X/2+BATTERY_SIDE_CLEARANCE+1.0
    for sign in (-1,1):
        part=part.fuse(box(2,BATTERY_Y,5,sign*side_x,BATTERY_CY,FLOOR))
        for y in BATTERY_STRAP_STATIONS:
            part=part.cut(box(3,7,FLOOR+5.4,sign*side_x,BATTERY_CY+y,-0.2)).clean()
    stop_y = BATTERY_Y/2+BATTERY_END_CLEARANCE+BATTERY_STOP_THICKNESS/2
    for sign in (-1,1):
        part=part.fuse(box(29,BATTERY_STOP_THICKNESS,5,0,BATTERY_CY+sign*stop_y,FLOOR))
    return part
