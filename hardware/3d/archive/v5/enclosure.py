"""dcleaner round enclosure V5 — parametric CadQuery concept, dimensions in mm.

Run: python enclosure.py (CadQuery 2.7 recommended).
Print orientations: base floor down; lid exterior roof down.
All hardware fit dimensions are provisional until physical measurement.
"""
from pathlib import Path
import cadquery as cq
from cadquery import Vector

OUT = Path(__file__).resolve().parent
D = 200.0
R = D / 2
WALL = 2.8
FLOOR = 3.2
BASE_H = 36.0
LID_H = 64.0
ROOF = 3.2
LIP_H = 4.0
LIP_CLEARANCE = 0.4  # radial
LIP_OUTER = R - WALL - LIP_CLEARANCE
LIP_INNER = LIP_OUTER - 2.0
WHEEL_X = 79.0
WHEEL_Y = 10.0
WHEEL_D = 71.0  # clearance envelope: actual diameter 67
WHEEL_W = 28.0  # clearance envelope: actual width 24
AXLE_Z = 24.5
WHEEL_SLOT_X = 63.5
WHEEL_SLOT_HALF_Y = 38.0
WHEEL_CLEARANCE_Z = AXLE_Z + WHEEL_D / 2 + 2.0
MOTOR_X = 51.0
MOTOR_Y = 27.0
MOTOR_RAIL_TOP = 14.0
BOLT_POSITIONS = [(-62.0,-62.0),(62.0,-62.0),(-52.0,69.0),(52.0,69.0)]
BATTERY_X = 65.0
BATTERY_Y = 75.0
BATTERY_H = 35.0
BATTERY_CY = 0.0
HATCH_Y = 65.0
BLOWER_Y = 2.0
BLOWER_Z = 44.0
BLOWER_SIZE = 75.0
BLOWER_H = 30.0
# Provisional interfaces: measure these on the actual blower before printing.
INLET_D = 48.0
EXHAUST_X = -18.0
EXHAUST_W = 34.0
EXHAUST_H = 20.0
EXHAUST_Z = 50.0
BIN_W, BIN_L, BIN_H = 60.0, 38.0, 90.5
BIN_Z = 5.0
DUCT_Z = 74.8
DUCT_Y = 9.0
DUCT_W, DUCT_L, DUCT_H = 58.0, 72.0, 17.6
T = 2.4
PORT_W, PORT_H, PORT_Z = 40.0, 12.0, 78.0

def box(w, l, h, x=0, y=0, z=0):
    return cq.Solid.makeBox(w, l, h, Vector(x-w/2, y-l/2, z))

def cylinder(r, h, x=0, y=0, z=0):
    return cq.Solid.makeCylinder(r, h, Vector(x,y,z))

def ring(r, inner, h, z):
    return cylinder(r,h,z=z).cut(cylinder(inner,h+0.2,z=z-0.1))

def wheel_cuts(z0,h):
    return [box(2*(R+3-WHEEL_SLOT_X), 2*WHEEL_SLOT_HALF_Y, h,
                sign*(R+3), WHEEL_Y, z0) for sign in (-1,1)]

def capsule_slot(shape, x,y, length,width,z,depth):
    # long axis Y, rounded ends
    cut=box(width,length-width,depth,x,y,z)
    for s in (-1,1):
        cut=cut.fuse(cylinder(width/2,depth,x,y+s*(length-width)/2,z))
    return shape.cut(cut)

def base():
    part=cylinder(R,FLOOR).fuse(ring(R,R-WALL,BASE_H-FLOOR,FLOOR))
    part=part.fuse(ring(R,LIP_INNER,2,BASE_H-2))
    part=part.fuse(ring(LIP_OUTER,LIP_INNER,LIP_H,BASE_H))
    # M3 pilot posts, base solid floor remains below screw pilot.
    for x,y in BOLT_POSITIONS:
        part=part.fuse(cylinder(5.3,BASE_H-FLOOR,x,y,FLOOR))
        part=part.cut(cylinder(1.25,11.5,x,y,BASE_H-11))
    # Two pairs of adjustable low-profile TT-motor support rails.
    for sign in (-1,1):
        for offset in (-7,7):
            part=part.fuse(box(5,64,MOTOR_RAIL_TOP-FLOOR,
                               sign*(MOTOR_X+offset),MOTOR_Y,FLOOR))
        # Two strap routes each side. Slots cut floor only.
        for y in (4,44):
            for x in (MOTOR_X-12,MOTOR_X+11):
                part=capsule_slot(part,sign*x,y,9,2.6,-0.2,FLOOR+0.4)
    # Battery cradle: flat pack, soft insulating pad and two nonconductive straps.
    for sign in (-1,1):
        part=part.fuse(box(2.0,64,5,sign*(BATTERY_X/2+1.5),BATTERY_CY,FLOOR))
        for y in (-20,20):
            part=part.cut(box(3.0,12,FLOOR+5.4,sign*(BATTERY_X/2+1.5),y,-0.2)).clean()
    # Raised blower support: open centre for inlet/duct; battery lifts out
    # between rails after blower removal. Fastening uses removable straps.
    for sign in (-1,1):
        x=sign*36.5
        for y in (-32,36):
            part=part.fuse(box(4,8,BLOWER_Z-3-FLOOR,x,y,FLOOR))
        part=part.fuse(box(4,79,3,x,BLOWER_Y,BLOWER_Z-3))
        for y in (-25,29):
            part=part.cut(box(2,5,3.4,x,y,BLOWER_Z-3.2))
    # Rear stop rail (leave open clearance for battery wires/BMS).
    part=part.fuse(box(52,3,5,0,-40,FLOOR))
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
    for cut in wheel_cuts(-1,BASE_H+LIP_H+2):
        part=part.cut(cut)
    return part.clean()

def lid():
    # Top facing printer bed: 45-degree edge taper for clean exterior.
    part=cq.Solid.makeCone(R-2,R,2).fuse(cylinder(R,LID_H-2,z=2))
    part=part.cut(cylinder(R-WALL,LID_H-ROOF+0.2,z=ROOF))
    # Wheel openings only below physical crown; leave roof clear.
    notch_start=BASE_H+LID_H-WHEEL_CLEARANCE_Z
    for cut in wheel_cuts(notch_start,LID_H-notch_start+1):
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
    # Rear exhaust opening; separate from the USB opening.
    part=part.cut(box(EXHAUST_W+2*T+1,24,EXHAUST_H+2*T+1,
                      EXHAUST_X,-96,BASE_H+LID_H-(EXHAUST_Z+EXHAUST_H+T+0.5)))
    return part.clean()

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
            part=part.fuse(box(2.2,2.2,21,x,y,74.5))
    # Finger grip on front interior wall.
    part=part.fuse(box(26,5,3,0,80.5,90))
    return part.clean()

def filter_frame():
    """Support for replaceable filter media; secure media with suitable adhesive/gasket."""
    part=box(52,2.4,20,0,50.9,75)
    return part.cut(box(40,4,12,0,50.9,78)).clean()

def plenum():
    """Upward blower intake to front bin. Top cover is separately printable."""
    p=box(DUCT_W,DUCT_L,DUCT_H,0,DUCT_Y,DUCT_Z)
    p=p.cut(box(DUCT_W-2*T,DUCT_L-2*T,DUCT_H,0,DUCT_Y,DUCT_Z+T))
    p=p.cut(cylinder(INLET_D/2,T+0.4,0,BLOWER_Y,DUCT_Z-0.2))
    p=p.cut(box(PORT_W,6,PORT_H,0,45,PORT_Z))
    for x in (-25,25):
        for y in (-23,41):
            p=p.fuse(cylinder(3.5,DUCT_H-T,x,y,DUCT_Z+T))
            p=p.cut(cylinder(1.25,8,x,y,DUCT_Z+DUCT_H-8))
    return p.clean()

def plenum_cover():
    p=box(DUCT_W,DUCT_L,T,0,DUCT_Y,DUCT_Z+DUCT_H)
    for x in (-25,25):
        for y in (-23,41):
            p=p.cut(cylinder(1.7,T+0.4,x,y,DUCT_Z+DUCT_H-0.2))
    return p.clean()

def exhaust_duct():
    """Provisional rear exhaust, cut to curved outer shell."""
    p=box(EXHAUST_W+2*T,65,EXHAUST_H+2*T,EXHAUST_X,-69,EXHAUST_Z-T)
    p=p.cut(box(EXHAUST_W,66,EXHAUST_H,EXHAUST_X,-69,EXHAUST_Z))
    return p.intersect(cylinder(R,EXHAUST_H+2*T,z=EXHAUST_Z-T)).clean()

def printable(part):
    return part.translate((0,0,-part.BoundingBox().zmin))

# V5 electronic bay and fabrication parameters (all lengths in mm).
BAY_RISE = 27.0
BAY_WIDTH, BAY_REAR, BAY_FRONT = 90.0, -88.5, -12.0
BAY_SIDE, BAY_PANEL = 2.5, 2.0
PCB_WIDTH, PCB_LENGTH, PCB_THICKNESS = 80.0, 70.0, 1.6
PCB_REAR, PCB_CORNER = -85.8, 5.0
PCB_GERBER_CENTER_X, PCB_GERBER_REAR_Y = 175.0, -123.25
PCB_GERBER_HOLES = [(140.0,-58.25), (165.5,-118.0), (198.5,-78.5)]
STANDOFF, BOSS_DIAMETER = 5.5, 8.5
INSERT_OUTER_DIAMETER, INSERT_LENGTH = 4.5, 3.0
INSERT_BORE = INSERT_OUTER_DIAMETER - 0.25
INSERT_PILOT_EXTRA = 0.4
SOCKET_HEIGHT = 8.0
USB_PORT_Z_OFFSET = 3.0  # estimated center above socket seating plane
USB_GERBER_X, USB_W, USB_H = 165.05, 25.0, 8.0
RESET_GERBER_X, RESET_Z_OFFSET = 144.52, 1.8
RESET_W, RESET_H = 7.5, 4.5
ROCKER_W, ROCKER_H = 15.4, 21.4
ROCKER_ANGLE, ROCKER_Z = 31.0, 19.5  # Z in lid construction coordinates
ROCKER_FACE_RADIUS, ROCKER_LAND_WIDTH, ROCKER_LAND_HEIGHT = 97.6, 25.0, 29.0
ROCKER_LAND_THICKNESS = 2.8
GLUE_KEY_OVERLAP, GLUE_KEY_WIDTH, GLUE_KEY_THICKNESS = 7.0, 12.0, 1.5
GLUE_SIDE_CLEARANCE, GLUE_END_CLEARANCE = 0.2, 0.3
M7_X, M7_Y, M7_Z = 223.0, 126.0, 230.0
EPS = 0.02

def gerber_to_lid(x, y):
    # Gerber top view is flipped about Y for the hanging, component-down PCB.
    return PCB_GERBER_CENTER_X-x, PCB_REAR+y-PCB_GERBER_REAR_Y

def panel_opening(width, height, center_x, center_z, center_y, depth, radius=0):
    opening = box(width,depth,height,center_x,center_y,center_z-height/2)
    if radius:
        opening = cq.Workplane(obj=opening).edges("|Y").fillet(radius).val()
    return opening

def rocker_panel(part):
    def at_angle(shape):
        return shape.rotate((0,0,0),(0,0,1),ROCKER_ANGLE)
    face_y = -ROCKER_FACE_RADIUS
    # Bring the flat mounting land into the curved wall with a shallow pocket.
    # Add a lip behind the new exterior face so the perimeter stays connected.
    land = box(ROCKER_LAND_WIDTH,ROCKER_LAND_THICKNESS+EPS,ROCKER_LAND_HEIGHT,
               0,face_y+ROCKER_LAND_THICKNESS/2-EPS/2,ROCKER_Z-ROCKER_LAND_HEIGHT/2)
    recess = box(ROCKER_LAND_WIDTH,12,ROCKER_LAND_HEIGHT,0,face_y-6,
                 ROCKER_Z-ROCKER_LAND_HEIGHT/2)
    aperture = panel_opening(ROCKER_W,ROCKER_H,0,ROCKER_Z,face_y,16)
    return part.fuse(at_angle(land)).cut(at_angle(recess),at_angle(aperture)).clean()

def electronic_lid():
    part = lid()
    wall_top = -BAY_RISE
    roof_inside = wall_top+ROOF
    bay_length = BAY_FRONT-BAY_REAR
    bay_center = (BAY_FRONT+BAY_REAR)/2
    outer = box(BAY_WIDTH,bay_length, BAY_RISE+ROOF+EPS,0,bay_center,wall_top)
    # Remove the entire interior through the old roof for vertical PCB insertion.
    inner_rear, inner_front = BAY_REAR+BAY_PANEL, BAY_FRONT-BAY_SIDE
    cavity = box(BAY_WIDTH-2*BAY_SIDE,inner_front-inner_rear,
                 ROOF+EPS-roof_inside,0,(inner_rear+inner_front)/2,roof_inside)
    part=part.fuse(outer).cut(cavity)
    pcb_back = roof_inside+STANDOFF
    pcb_face = pcb_back+PCB_THICKNESS
    for gx,gy in PCB_GERBER_HOLES:
        x,y=gerber_to_lid(gx,gy)
        boss=cylinder(BOSS_DIAMETER/2,STANDOFF+EPS,x,y,roof_inside-EPS)
        bore_depth=INSERT_LENGTH+INSERT_PILOT_EXTRA
        drill=cylinder(INSERT_BORE/2,bore_depth+EPS,x,y,pcb_back-bore_depth)
        part=part.fuse(boss).cut(drill)
    usb_x,_=gerber_to_lid(USB_GERBER_X,PCB_GERBER_REAR_Y)
    reset_x,_=gerber_to_lid(RESET_GERBER_X,PCB_GERBER_REAR_Y)
    panel_y = BAY_REAR+BAY_PANEL/2
    usb=panel_opening(USB_W,USB_H,usb_x,pcb_face+SOCKET_HEIGHT+USB_PORT_Z_OFFSET,
                      panel_y,BAY_PANEL+2,1.25)
    reset=panel_opening(RESET_W,RESET_H,reset_x,pcb_face+RESET_Z_OFFSET,
                        panel_y,BAY_PANEL+2,0.65)
    return rocker_panel(part.cut(usb,reset)), pcb_back

def split_shell(part, floor_thickness, key_positions):
    # Print the front and rear separately, then slide along Y to seat the keys.
    rear_region=box(220,110,160,0,-55,-50)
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
        x,y=gerber_to_lid(gx,gy)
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
    lower=base()
    upper,pcb_back=electronic_lid()
    front,rear=split_shell(lower,FLOOR,(-50,-19,19,50))
    top_front,top_rear=split_shell(upper,ROOF,(-72,-25,25,72))
    hatch_print=hatch()
    top_assembled=[install_lid(p) for p in (top_front,top_rear)]
    installed=hatch_print.translate((0,HATCH_Y,BASE_H+LID_H-3.6))
    accessories=[("dust_bin",dust_bin()),("filter_frame",filter_frame()),
                 ("suction_plenum",plenum()),("plenum_cover",plenum_cover()),
                 ("exhaust_duct",exhaust_duct())]
    shell=[("base_front",front),("base_rear",rear),
           ("top_base_front",top_assembled[0]),("top_base_rear",top_assembled[1])]
    pcb=install_lid(pcb_model(pcb_back))
    yd = install_lid(box(28,58,12,PCB_GERBER_CENTER_X-USB_GERBER_X,
                         PCB_REAR+29,pcb_back+PCB_THICKNESS))
    check_overlaps(("PCB",pcb),shell+accessories)
    check_overlaps(("YD provisional stack",yd),shell+accessories)
    check_overlaps(("front base",front), shell[2:]+accessories)
    check_overlaps(("rear base",rear), shell[2:]+accessories)
    for pair in shell[2:]:
        check_overlaps(pair,accessories+[("dust_hatch",installed)])
    sweep=box(BIN_W,BIN_L,BASE_H+LID_H+BAY_RISE,0,HATCH_Y,BIN_Z)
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
    print("PCB mount centers in assembled XY:",[gerber_to_lid(*point) for point in PCB_GERBER_HOLES])

if __name__=="__main__":
    export()
