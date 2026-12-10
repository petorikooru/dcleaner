"""Build the full V17 enclosure and all STEP and STL files."""

import cadquery as cq
from cadquery import Vector
from .airflow import dust_bin, exhaust_duct, filter_frame, hatch, plenum, plenum_cover
from .chassis import electronic_base, lid
from .dimensions import (
    AXLE_Z,
    BASE_H,
    BATTERY_CY,
    BATTERY_H,
    BATTERY_X,
    BATTERY_Y,
    BATTERY_Z,
    BIN_L,
    BIN_W,
    BIN_Z,
    BLOWER_H,
    BLOWER_L,
    BLOWER_W,
    BLOWER_Y,
    BLOWER_Z,
    DUCT_H,
    DUCT_Z,
    FLOOR,
    HATCH_Y,
    LED_BODY_D,
    LED_EYE_Z,
    LED_REAR_CLEARANCE,
    LID_H,
    LIFT_BRACKET_T,
    LIFT_X,
    LIFT_Y,
    MOTOR_BODY_H,
    MOTOR_BODY_L,
    MOTOR_BODY_W,
    MOTOR_FIT_ALLOWANCE,
    MOTOR_RAIL_TOP,
    MOTOR_X,
    MOTOR_Y,
    PCB_GERBER_CENTER_X,
    PCB_GERBER_HOLES,
    PCB_REAR,
    PCB_THICKNESS,
    PCB_Z,
    PD_BOARD_REAR,
    PD_L,
    PD_PCB_T,
    PD_PORT_ABOVE_PCB,
    PD_PORT_Z,
    PD_W,
    PD_WIRE_ALLOWANCE,
    PD_X,
    R,
    REAR_DEPTH,
    ROCKER_X,
    ROCKER_Z,
    ROOF,
    T,
    USB_GERBER_X,
    WALL,
    WHEEL_BODY_D,
    WHEEL_D,
    WHEEL_W,
    WHEEL_X,
    WHEEL_Y,
)
from .drive import axle_pass_cuts
from .electronics import eye_position, gerber_to_base, pcb_model
from .exporting import check_overlaps, save_part
from .geometry import box, cylinder
from .lift_switch import lift_switch_bracket
from .profile import install_lid, split_shell


def build(output_dir):
    output_dir.mkdir(parents=True, exist_ok=True)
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
    references = validate_and_build_references(shell, installed, accessories)
    for name,part in [("base_front",front),("base_rear",rear),
                      ("top_base_front",top_front.mirror("XZ")),
                      ("top_base_rear",top_rear.mirror("XZ")),("dust_hatch",hatch_print)]+[
                      (n,p.rotate((0,0,0),(1,0,0),-90) if n in ("filter_frame","exhaust_duct") else p)
                      for n,p in accessories]:
        save_part(name,part,output_dir)
    export_assembly(output_dir, shell, installed, accessories, references)
    print("PCB mount centers in assembled XY:",[gerber_to_base(*point) for point in PCB_GERBER_HOLES])


def validate_and_build_references(shell, installed, accessories):
    """Create hardware keepout solids and check the assembled clearances."""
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
    for base_half in shell[:2]:
        check_overlaps(base_half, shell[2:] + accessories)
    for pair in shell[2:]:
        check_overlaps(pair,accessories+[("dust_hatch",installed)])
    sweep=box(BIN_W,BIN_L,BASE_H+LID_H,0,HATCH_Y,BIN_Z)
    check_overlaps(("bin extraction",sweep),shell+accessories[2:])
    return {
        "pcb_fit_reference": [pcb, yd],
        "drive_fit_reference": drive_envelopes,
        "battery_fit_reference": [battery, blower],
        "pd_inlet_fit_reference": [pd_board, pd_components],
        "lift_switch_fit_reference": [lift_body, lift_lever],
    }


def export_assembly(output_dir, shell, installed, accessories, references):
    """Write the clean assembly and the individual fit-reference assemblies."""
    assembly = [part for _, part in shell] + [installed]
    assembly.extend(part for _, part in accessories)
    cq.exporters.export(cq.Compound.makeCompound(assembly),
                        str(output_dir / "assembled_enclosure.step"))
    for name, hardware in references.items():
        cq.exporters.export(cq.Compound.makeCompound(assembly + hardware),
                            str(output_dir / f"{name}.step"))
