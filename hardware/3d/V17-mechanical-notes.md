# dcleaner enclosure V17

The flat shell is 73 mm tall above the bottom of the base, or 77.4 mm to the top of the original hatch grip. The footprint is 200 × 213.5 mm. Front is +Y and up is +Z. The semicircular front meets straighter sides and 36 mm rear shoulder radii. The rear retains a flat control panel. A 4 mm bevel wraps the roof and a 1.2 mm bevel softens the lower edge. The preview uses a uniform ivory shell and muted teal hatch as an illustrative finish. The exported geometry can be printed in any color. The four shell halves still use the V8 glued tab-and-pocket seams, gearbox mounts, and lower rear PCB, USB-C, reset and rocker layout.

## Rear lift detector

The base has an 11 × 22 mm pocket beside the rear caster and a separate adjustable bracket for a D2F-01FL2 roller-lever microswitch. Fit the bracket with two M2.5 screws through the base and mount the switch with two M2 screws and washers in the vertical slots on 6.5 mm centers. Insert the bracket tongue through the floor pocket. Install the switch inverted with its roller toward the floor and its pins inside. The pocket gives the switch body room to sit partly below the base plane at some adjustment settings. The caster and drive wheels carry the robot.

On a level surface, fit the caster and drive wheels first. With the drive and blower disabled, adjust the switch until it actuates with a small amount of travel remaining. Tighten the bracket and verify it releases each time you lift the robot. Check the actual roller clearance and keep the floor from loading the switch beyond its permitted travel. One rear switch senses full pickup and may stay pressed during front-only tilt. The model checks nominal clearances only.

This release contains the mechanical mount. Firmware can use confirmed ground contact as a run permissive, pause on loss of contact and resume an already-active cleaning job after contact is stable. The switch should drive a signal input.

## USB-C power input

The power inlet is directly above the rear rocker switch and is separate from the original ESP32 USB-C opening. It is a 13 × 7.5 mm rounded opening centered 51 mm above the bottom of the base. An interior slide-in cradle accepts a 20 × 31 mm PD decoy with the connector centered on the 20 mm edge. The board slides in toward the rear panel from the front of the chassis. Guide channels assume 1.6 mm board thickness and reserve about 1 mm at each PCB edge. A small tie can retain the board in the cradle.

The connector body offset, PCB thickness, and component heights are assumptions to check against the actual board. Confirm that the cable plugs in fully through the 2.8 mm wall and the board edge and leads clear the cradle. The fit STEP contains a nominal board and component/wire envelope.

The PD decoy supplies negotiated 12 V. Connect its output to a separate charger matched to the battery chemistry and series cell count. Connect the battery to that charger according to its specifications.

## Wheel debris liners

Both tire bays are separated from the motor and electronics compartment by fixed printed inner walls and curved liners over the tires. The liners are integrated into the split shell and follow the existing locating lip. Each inner wall is 1.2 mm thick at the axle, with a 9 mm pass-through for the shaft or hub neck. The tire openings remain open to the floor so debris can fall out. The shaft and shell joins have small openings, so these are splash and debris shields. They are not a sealed dust enclosure.

CAD checks use the 70 × 30 mm wheel envelopes and gearbox keepouts. Verify that the actual hub neck fits the 9 mm opening and the axle still engages fully. Fitting the tire and rotating it by hand before powered operation can catch molding protrusions and print shrinkage. Keep resin supports away from the shaft opening and clear all cured resin from the wheel wells.

## Wheel arches

The cylindrical wheel arches replace the previous rectangular cutouts. They follow the wheel profile across the lid and base so the shell covers more of the wheel corners. The nominal wheel is 66 mm in diameter and 27 mm wide. CAD clearance was checked with a 70 × 30 mm envelope, corresponding to 2 mm radial and 1.5 mm axial allowance per side. The axle height and wheel center locations carry forward. The nominal caster height with these 66 mm wheels is 8.5 mm from mounting face to floor for a level chassis. Leave room for hub features or tire runout beyond the measured wheel body. Physical rotation and installation have not been tested.

## Front LED eyes and exterior finish

Two plain 5.2 mm through-holes sit symmetrically 60 mm apart and 46 mm above the base datum. Each accepts one nominal 5 mm LED from inside. The solid has no LED counterbore or bezel. A 7 mm nominal keepout per LED behind the wall was checked against the printed parts. Fold and route the leads behind the flange to respect the dust bin clearance. Check the seating depth and physical fit after curing. The preview shows sample amber lenses.

The exterior remains flush across the keyed print splits and carries no added panel lines. To make the bonded joint visually seamless, level the cured adhesive and blend the seam before painting. The lid-to-base joint stays removable for service.

## Battery

The 65 × 35 × 35 mm pack is rotated 90° in plan. Its 65 mm length now runs front to rear. The new retainers provide nominal clear dimensions of 36 mm across and 67 mm long. The model assumes a 0.8 mm insulating pad and 1.0 mm vertical clearance between the pack and the blower. Keep the battery lead exit clear of the blower support and allow for wrapping, straps, connectors, and manufacturing variation during dry fit.

## Blower and air path

The reference is the two-wire Delta BFB0512HH (12 V), nominal 51 × 51.3 × 15 mm. The clearance model reserves 15.5 mm thickness, and the cradle provides two strap paths around the intake. The original 75 mm blower rails were replaced. The inlet path is through the Ø31 mm plenum opening. The rear duct is rectangular and has an 18.4 × 12.8 mm bore for the nominal 17.6 × 12.2 mm discharge.

Delta mechanical reference: https://www.delta-fan.com/Download/Spec/BFB0512HH.pdf

The duct assumes a rearward discharge with center X = −15.5 mm and a 0.7 mm sealing gap along the duct axis. That outlet location is a modeled estimate. Dry-fit the actual blower and check its orientation, outlet center and gasket compression before printing the whole shell. `EXHAUST_X`, `EXHAUST_Z` and `EXHAUST_GASKET_GAP` are adjustable in the source. The top inlet and rear exhaust both require separate seals. The 1.5 mm nominal plenum-to-roof clearance assumes flush plenum cover screws. Keep the exhaust gasket clear of the rectangular flow opening and secure the duct at the rear panel. Check assembled airflow and dust isolation with the real motor and filter.

Use the V17 duct, dust bin, plenum and cover with the shorter shell. The old 30 mm blower no longer fits this revision. Both the battery-to-blower and roof gaps are physical dry-fit checks rather than verified installed values.

## Files

The archive includes STEP and STL for each printable part, plus the editable CadQuery 2.7 model, assembly STEP, preview and validation log. The reference STEP files add clearance envelopes for the battery and blower, original PCB, and motors and wheels. Run `python enclosure.py` in a separate working copy to regenerate.

| Shell part | Bare STL bounds, X × Y × Z (mm) |
| --- | --- |
| Base front | 186.500 × 107 × 40 |
| Base rear | 200 × 113.5 × 40 |
| Top-base front | 200 × 107 × 37 |
| Top-base rear | 200 × 113.5 × 37 |

The bare halves fit the nominal Photon Mono M7 print area before adding supports and rafts. The CAD checked modeled clearances, including the battery and blower volumes, both motor and wheel envelopes, the electronics and bin extraction. The STL checks covered closure, winding, zero-area faces and intersections between triangles without shared vertices. Individual STEP files were re-imported and checked against their source dimensions.
