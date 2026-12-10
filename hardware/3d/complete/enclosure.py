"""dcleaner rounded enclosure V17 — parametric CadQuery concept, dimensions in mm.

Run: python enclosure.py (CadQuery 2.7 recommended).
Print orientations: base floor down; lid exterior roof down.
All hardware fit dimensions are provisional until physical measurement.
"""
from pathlib import Path
from math import asin, degrees, sqrt
import cadquery as cq
from cadquery import Vector

OUT = Path(__file__).resolve().parent
REAR_DEPTH, REAR_CORNER = 113.5, 36.0
ROOF_BEVEL, FLOOR_BEVEL = 4.0, 1.2
LED_EYE_Z, LED_EYE_SPACING = 46.0, 60.0
LED_BODY_D, LED_HOLE_D = 5.0, 5.2
LED_REAR_CLEARANCE = 7.0
PCB_REAR, PCB_Z = -109.9, 15.0
PCB_WIDTH, PCB_LENGTH, PCB_THICKNESS, PCB_CORNER = 80.0, 70.0, 1.6, 5.0
PCB_GERBER_CENTER_X, PCB_GERBER_REAR_Y = 175.0, -123.25
PCB_GERBER_HOLES = [(140.0,-58.25), (165.5,-118.0), (198.5,-78.5)]
BOSS_DIAMETER = 8.5
INSERT_OUTER_DIAMETER, INSERT_LENGTH = 4.5, 3.0
INSERT_BORE, INSERT_PILOT_EXTRA = INSERT_OUTER_DIAMETER-0.25, 0.4
SOCKET_HEIGHT, USB_PORT_Z_OFFSET = 8.0, 3.0
USB_GERBER_X, USB_W, USB_H = 165.05, 25.0, 8.0
RESET_GERBER_X, RESET_Z_OFFSET = 144.52, 1.8
RESET_W, RESET_H = 7.5, 4.5
ROCKER_W, ROCKER_H, ROCKER_X, ROCKER_Z = 15.4, 21.4, 52.0, 20.5
PD_W, PD_L, PD_PCB_T = 20.0, 31.0, 1.6
PD_X, PD_PORT_Z = ROCKER_X, 51.0
PD_PORT_W, PD_PORT_H = 13.0, 7.5
PD_BOARD_REAR = -110.5
PD_PORT_ABOVE_PCB = 1.7
PD_CHANNEL_PLAY = 0.6
PD_WIRE_ALLOWANCE = 8.0
LIFT_X, LIFT_Y = 42.0, -72.0
LIFT_WINDOW_W, LIFT_WINDOW_L = 11.0, 22.0
LIFT_WINDOW_OFFSET = 3.1
LIFT_BOLT_OFFSET, LIFT_BASE_BOLT_D = 16.5, 2.8
LIFT_BRACKET_T = 2.8
LIFT_SWITCH_PITCH, LIFT_SWITCH_SLOT_W = 6.5, 2.25
LIFT_SWITCH_SLOT_H, LIFT_SWITCH_SLOT_Z = 8.0, 3.0
D = 200.0
R = D / 2
WALL = 2.8
FLOOR = 3.2
BASE_H = 36.0
LID_H = 37.0
ROOF = 3.2
LIP_H = 4.0
LIP_CLEARANCE = 0.4  # radial
LIP_OUTER = R - WALL - LIP_CLEARANCE
LIP_INNER = LIP_OUTER - 2.0
WHEEL_X = 79.0
WHEEL_Y = 10.0
WHEEL_BODY_D, WHEEL_BODY_W = 66.0, 27.0
WHEEL_RADIAL_CLEARANCE, WHEEL_AXIAL_CLEARANCE = 2.0, 1.5
WHEEL_D = WHEEL_BODY_D+2*WHEEL_RADIAL_CLEARANCE
WHEEL_W = WHEEL_BODY_W+2*WHEEL_AXIAL_CLEARANCE
AXLE_Z = 24.5
WHEEL_SLOT_X = WHEEL_X-WHEEL_W/2
WHEEL_LINER_WALL = 1.2
WHEEL_LINER_CURVE = 2.0
AXLE_PASS_D = 9.0
MOTOR_X = 50.7
MOTOR_BODY_L, MOTOR_BODY_W, MOTOR_BODY_H = 70.0, 22.0, 18.0
MOTOR_FIT_ALLOWANCE = 2.0  # total extra per dimension
MOTOR_AXLE_FROM_GEARBOX_END = 10.0
MOTOR_AXLE_ABOVE_BOTTOM = 10.0
MOTOR_Y = WHEEL_Y - MOTOR_AXLE_FROM_GEARBOX_END + MOTOR_BODY_L/2
MOTOR_RAIL_TOP = AXLE_Z - MOTOR_AXLE_ABOVE_BOTTOM
MOTOR_STRAP_STATIONS = (17.0, 50.0)
BOLT_POSITIONS = [(-62.0,-62.0),(62.0,-62.0),(-43.0,77.5),(43.0,77.5)]
BATTERY_X = 35.0
BATTERY_Y = 65.0
BATTERY_H = 35.0
BATTERY_CY = 0.0
BATTERY_PAD = 0.8
BATTERY_Z = FLOOR+BATTERY_PAD
BATTERY_SIDE_CLEARANCE = 0.5
BATTERY_END_CLEARANCE = 1.0
BATTERY_STRAP_STATIONS = (-17.0,17.0)
BATTERY_STOP_THICKNESS = 3.0
HATCH_Y = 65.0
# Delta BFB0512HH, mounted intake-up with side discharge toward the rear.
BLOWER_Y = -9.0
BLOWER_Z = BATTERY_Z+BATTERY_H+1.0
BLOWER_W, BLOWER_L, BLOWER_H = 51.0, 51.3, 15.5  # conservative thickness
BLOWER_RAIL_X, BLOWER_RAIL_W, BLOWER_RAIL_L = 22.5, 5.0, 51.0
BLOWER_POST_Y = (-22.0,4.0)
INLET_D = 31.0
EXHAUST_X = -15.5  # nominal side discharge center, adjustable after physical fit
EXHAUST_W, EXHAUST_H = 17.6, 12.2
EXHAUST_W_CLEAR, EXHAUST_H_CLEAR = 0.8, 0.6
EXHAUST_Z = BLOWER_Z+1.8-EXHAUST_H_CLEAR/2
EXHAUST_GASKET_GAP = 0.7
BIN_W, BIN_L = 60.0, 38.0
BIN_Z = 5.0
BIN_H = BASE_H+LID_H-BIN_Z-4.5
DUCT_Z = BLOWER_Z+BLOWER_H+0.8
DUCT_Y = 8.3
DUCT_W, DUCT_L, DUCT_H = 58.0, 73.4, 9.6
T = 2.4
PORT_W, PORT_H, PORT_Z = 48.0, 6.7, DUCT_Z+2.6
FILTER_W, FILTER_H, FILTER_Z = 54.0, 15.0, PORT_Z-5.9
PLENUM_FASTENER_Y = (-23,39)

def box(w, l, h, x=0, y=0, z=0):
    return cq.Solid.makeBox(w, l, h, Vector(x-w/2, y-l/2, z))

def cylinder(r, h, x=0, y=0, z=0):
    return cq.Solid.makeCylinder(r, h, Vector(x,y,z))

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

def capsule_slot(shape, x,y, length,width,z,depth):
    # long axis Y, rounded ends
    cut=box(width,length-width,depth,x,y,z)
    for s in (-1,1):
        cut=cut.fuse(cylinder(width/2,depth,x,y+s*(length-width)/2,z))
    return shape.cut(cut)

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
    # Two pairs of adjustable low-profile TT-motor support rails.
    for sign in (-1,1):
        for offset in (-7,7):
            part=part.fuse(box(5,MOTOR_BODY_L+MOTOR_FIT_ALLOWANCE,MOTOR_RAIL_TOP-FLOOR,
                               sign*(MOTOR_X+offset),MOTOR_Y,FLOOR))
        # Two strap routes each side. Slots cut floor only.
        for y in MOTOR_STRAP_STATIONS:
            for x in (MOTOR_X-12,MOTOR_X+11):
                part=capsule_slot(part,sign*x,y,9,2.6,-0.2,FLOOR+0.4)
    # Battery cradle: the pad and nonconductive straps are fitted at assembly.
    side_x = BATTERY_X/2+BATTERY_SIDE_CLEARANCE+1.0
    for sign in (-1,1):
        part=part.fuse(box(2,BATTERY_Y,5,sign*side_x,BATTERY_CY,FLOOR))
        for y in BATTERY_STRAP_STATIONS:
            part=part.cut(box(3,7,FLOOR+5.4,sign*side_x,BATTERY_CY+y,-0.2)).clean()
    stop_y = BATTERY_Y/2+BATTERY_END_CLEARANCE+BATTERY_STOP_THICKNESS/2
    for sign in (-1,1):
        part=part.fuse(box(29,BATTERY_STOP_THICKNESS,5,0,BATTERY_CY+sign*stop_y,FLOOR))
    # Low cradle pads under the blower, with two strap routes outside the battery.
    for sign in (-1,1):
        x=sign*BLOWER_RAIL_X
        for y in BLOWER_POST_Y:
            part=part.fuse(box(BLOWER_RAIL_W,8,BLOWER_Z-3-FLOOR,x,y,FLOOR))
        part=part.fuse(box(BLOWER_RAIL_W,BLOWER_RAIL_L,3,x,BLOWER_Y,BLOWER_Z-3))
        for y in (-29.0,11.0):
            part=part.cut(box(2,5,3.4,x,y,BLOWER_Z-3.2))
    # Four caster mounting slots; actual caster stand-off selected after fit test.
    for x in (-12,12):
        for y in (-78,-66):
            part=capsule_slot(part,x,y,8,3.4,-0.2,FLOOR+0.4)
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
    # Sensor beam aperture and wheel clearance openings.
    part=part.cut(box(24,15,14,0,96,15))
    for cut in wheel_arch_cuts(AXLE_Z):
        part=part.cut(cut)
    return part.cut(exhaust_opening(),*axle_pass_cuts(),*lift_base_cuts()).clean()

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

def eye_position(shape, side):
    angle = degrees(asin(LED_EYE_SPACING/(2*R)))
    return shape.rotate((0,0,0),(0,0,1),-side*angle)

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

def assembled_lid(shape):
    return shape.rotate((0,0,0),(1,0,0),180).translate((0,0,BASE_H+LID_H))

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

def printable(part):
    return part.translate((0,0,-part.BoundingBox().zmin))

GLUE_KEY_OVERLAP, GLUE_KEY_WIDTH, GLUE_KEY_THICKNESS = 7.0, 12.0, 1.5
GLUE_SIDE_CLEARANCE, GLUE_END_CLEARANCE = 0.2, 0.3
M7_X, M7_Y, M7_Z = 223.0, 126.0, 230.0
EPS = 0.02

def gerber_to_base(x, y):
    return x-PCB_GERBER_CENTER_X, PCB_REAR+y-PCB_GERBER_REAR_Y

def panel_opening(width, height, center_x, center_z, center_y, depth, radius=0):
    opening = box(width,depth,height,center_x,center_y,center_z-height/2)
    if radius:
        opening = cq.Workplane(obj=opening).edges("|Y").fillet(radius).val()
    return opening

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

def install_lid(part):
    return assembled_lid(part.mirror("XZ"))

def pcb_model(pcb_back):
    board = box(PCB_WIDTH,PCB_LENGTH,PCB_THICKNESS,0,
                PCB_REAR+PCB_LENGTH/2,pcb_back)
    board = cq.Workplane(obj=board).edges("|Z").fillet(PCB_CORNER).val()
    for gx,gy in PCB_GERBER_HOLES:
        x,y=gerber_to_base(gx,gy)
        board=board.cut(cylinder(1.5,PCB_THICKNESS+2*EPS,x,y,pcb_back-EPS))
    return board

def save_part(name, part):
    assert part.isValid() and len(part.Solids())==1,name
    part=printable(part)
    bounds=part.BoundingBox()
    print(f"{name} print bounds {bounds.xlen:.3f} x {bounds.ylen:.3f} x {bounds.zlen:.3f} mm")
    if name.startswith(("base_", "top_base_")):
        assert bounds.xlen<M7_X and bounds.ylen<M7_Y and bounds.zlen<M7_Z
    step_path=OUT/f"{name}.step"
    cq.exporters.export(part,str(step_path))
    check=cq.importers.importStep(str(step_path)).val()
    assert check.isValid() and len(check.Solids())==1,name
    for dim in ("xmin","xmax","ymin","ymax","zmin","zmax"):
        assert abs(getattr(bounds,dim)-getattr(check.BoundingBox(),dim)) < 0.01,(name,dim)
    cq.exporters.export(part,str(OUT/f"{name}.stl"),tolerance=0.05,angularTolerance=0.09)

def check_overlaps(reference, others):
    name,part=reference
    for other,solid in others:
        overlap=part.intersect(solid).Volume()
        print(f"{name} / {other} overlap {overlap:.5f} mm³")
        assert overlap<0.01,(name,other,overlap)

def export():
    lower=electronic_base()
    upper=lid()
    front,rear=split_shell(lower,FLOOR,(-50,-19,19,50))
    top_front,top_rear=split_shell(upper,ROOF,(-72,-25,25,72))
    hatch_print=hatch()
    top_assembled=[install_lid(p) for p in (top_front,top_rear)]
    installed=hatch_print.translate((0,HATCH_Y,BASE_H+LID_H-3.6))
    accessories=[("dust_bin",dust_bin()),("filter_frame",filter_frame()),
                 ("suction_plenum",plenum()),("plenum_cover",plenum_cover()),
                 ("exhaust_duct",exhaust_duct()),("lift_switch_bracket",lift_switch_bracket())]
    shell=[("base_front",front),("base_rear",rear),
           ("top_base_front",top_assembled[0]),("top_base_rear",top_assembled[1])]
    pcb=pcb_model(PCB_Z)
    # Nominal inverted D2F body, with additional width/length for case tolerance.
    floor_z=AXLE_Z-WHEEL_BODY_D/2
    switch_datum=floor_z+13.0-0.25
    lift_body=box(6.0,13.1,6.6,LIFT_X+LIFT_BRACKET_T/2+3.0,LIFT_Y,switch_datum-6.6)
    lift_lever=box(4.0,16.0,11.0,LIFT_X+LIFT_BRACKET_T/2+3.0,LIFT_Y,switch_datum-16.5)
    check_overlaps(("lift switch body",lift_body),shell+[(n,p) for n,p in accessories
                   if n!="lift_switch_bracket"]+[("PCB",pcb)])
    check_overlaps(("lift lever envelope",lift_lever),shell)
    check_overlaps(("lift bracket",accessories[-1][1]),shell+[("PCB",pcb)])
    pd_board=box(PD_W,PD_L,PD_PCB_T,PD_X,PD_BOARD_REAR+PD_L/2,
                 PD_PORT_Z-PD_PORT_ABOVE_PCB-PD_PCB_T)
    pd_components=box(16,PD_L+PD_WIRE_ALLOWANCE,7,PD_X,
                      PD_BOARD_REAR+(PD_L+PD_WIRE_ALLOWANCE)/2,
                      PD_PORT_Z-PD_PORT_ABOVE_PCB)
    check_overlaps(("PD board",pd_board),shell+accessories)
    check_overlaps(("PD components and wire allowance",pd_components),shell+accessories)
    yd = box(28,58,12,USB_GERBER_X-PCB_GERBER_CENTER_X,
             PCB_REAR+29,PCB_Z+PCB_THICKNESS)
    battery=box(BATTERY_X,BATTERY_Y,BATTERY_H,0,BATTERY_CY,BATTERY_Z)
    blower=box(BLOWER_W,BLOWER_L,BLOWER_H,0,BLOWER_Y,BLOWER_Z)
    led_body=cq.Solid.makeCylinder(LED_BODY_D/2,WALL+1,
                                   Vector(0,R+0.1,LED_EYE_Z),Vector(0,-1,0))
    led_wiring=box(8,LED_REAR_CLEARANCE,8,0,R-WALL-LED_REAR_CLEARANCE/2-0.2,LED_EYE_Z-4)
    for side,label in [(-1,"left"),(1,"right")]:
        check_overlaps((f"{label} nominal LED body",eye_position(led_body,side)),shell)
        check_overlaps((f"{label} LED flange and wiring allowance",
                        eye_position(led_wiring,side)),shell+accessories)
    check_overlaps(("installed hatch",installed),accessories)
    check_overlaps(("battery",battery),shell+accessories+[("blower",blower)])
    check_overlaps(("blower",blower),shell+accessories)
    roof_clearance=BASE_H+LID_H-ROOF-(DUCT_Z+DUCT_H+T)
    blower_clearance=BLOWER_Z-(BATTERY_Z+BATTERY_H)
    print(f"Nominal plenum-to-roof clearance: {roof_clearance:.2f} mm")
    print(f"Nominal battery-to-blower clearance: {blower_clearance:.2f} mm")
    assert roof_clearance>=0.99 and blower_clearance>=0.99
    caster_heads=[(f"caster fastener at {x},{y}",cylinder(4,6,x,y,FLOOR))
                  for x in (-12,12) for y in (-78,-66)]
    for side,axle in zip((-1,1),axle_pass_cuts()):
        check_overlaps((f"axle pass-through {side}",axle),shell)
    drive_envelopes=[]
    for sign in (-1,1):
        motor=box(MOTOR_BODY_W+MOTOR_FIT_ALLOWANCE,MOTOR_BODY_L+MOTOR_FIT_ALLOWANCE,
                  MOTOR_BODY_H+MOTOR_FIT_ALLOWANCE,sign*MOTOR_X,MOTOR_Y,MOTOR_RAIL_TOP)
        wheel=cq.Solid.makeCylinder(WHEEL_D/2,WHEEL_W,
                  Vector(sign*WHEEL_X-WHEEL_W/2,WHEEL_Y,AXLE_Z),Vector(1,0,0))
        check_overlaps((f"motor keepout {sign}",motor),
                       shell+accessories+[("wheel",wheel),("PCB",pcb),("battery",battery),("blower",blower)])
        check_overlaps((f"wheel keepout {sign}",wheel),shell+accessories)
        drive_envelopes.extend([motor,wheel])
    check_overlaps(("PCB",pcb),[("battery",battery),("blower",blower)]+caster_heads)
    check_overlaps(("YD provisional stack",yd),[("battery",battery),("blower",blower)])
    rocker_keepout=box(20,21,24,ROCKER_X,-REAR_DEPTH+WALL+10.5,ROCKER_Z-12)
    check_overlaps(("rocker provisional body",rocker_keepout),
                   [("PCB",pcb),("YD",yd),("battery",battery),("blower",blower)]+accessories)
    check_overlaps(("PCB",pcb),shell+accessories)
    check_overlaps(("YD provisional stack",yd),shell+accessories)
    check_overlaps(("front base",front), shell[2:]+accessories)
    check_overlaps(("rear base",rear), shell[2:]+accessories)
    for pair in shell[2:]:
        check_overlaps(pair,accessories+[("dust_hatch",installed)])
    sweep=box(BIN_W,BIN_L,BASE_H+LID_H,0,HATCH_Y,BIN_Z)
    check_overlaps(("bin extraction",sweep),shell+accessories[2:])
    for name,part in [("base_front",front),("base_rear",rear),
                      ("top_base_front",top_front.mirror("XZ")),
                      ("top_base_rear",top_rear.mirror("XZ")),("dust_hatch",hatch_print)]+[
                      (n,p.rotate((0,0,0),(1,0,0),-90) if n in ("filter_frame","exhaust_duct") else p)
                      for n,p in accessories]:
        save_part(name,part)
    assembly=[p for _,p in shell]+[installed]+[p for _,p in accessories]
    cq.exporters.export(cq.Compound.makeCompound(assembly),str(OUT/"assembled_enclosure.step"))
    cq.exporters.export(cq.Compound.makeCompound(assembly+[pcb,yd]),str(OUT/"pcb_fit_reference.step"))
    cq.exporters.export(cq.Compound.makeCompound(assembly+drive_envelopes),
                        str(OUT/"drive_fit_reference.step"))
    cq.exporters.export(cq.Compound.makeCompound(assembly+[battery,blower]),
                        str(OUT/"battery_fit_reference.step"))
    cq.exporters.export(cq.Compound.makeCompound(assembly+[pd_board,pd_components]),
                        str(OUT/"pd_inlet_fit_reference.step"))
    cq.exporters.export(cq.Compound.makeCompound(assembly+[lift_body,lift_lever]),
                        str(OUT/"lift_switch_fit_reference.step"))
    print("PCB mount centers in assembled XY:",[gerber_to_base(*point) for point in PCB_GERBER_HOLES])

if __name__=="__main__":
    export()
