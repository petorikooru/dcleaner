# dcleaner V17 CAD source

The complete parametric enclosure model, organized by component. The current model includes the split enclosure, wheel arches and liners, battery cradle, dust and airflow parts, rear PCB controls, front LEDs, USB-C power inlet, and adjustable lift-switch bracket.

## Build

Run these commands from the project folder with Python in an environment that supports CadQuery 2.7:

```bash
python -m pip install -r requirements.txt
python enclosure.py --output exports
```

The build runs hardware and shell clearance checks, then writes each printable part as STL and STEP, the assembled enclosure, and the fit-reference STEP files.

## Source map

| File | What it owns |
| --- | --- |
| `enclosure.py` | Command-line entry point |
| `dcleaner/dimensions.py` | Shared dimensions in millimeters and hardware assumptions |
| `dcleaner/chassis.py` | Base, lid, front sensor mount, and integration |
| `dcleaner/profile.py` | Curved exterior, lip, shell splits and glue keys |
| `dcleaner/drive.py` | Motor rails, caster slots, wheel arches, liners and axle openings |
| `dcleaner/airflow.py` | Blower supports, dust bin, filter, plenum, cover, exhaust and hatch |
| `dcleaner/electronics.py` | Battery cradle, PCB geometry, LED alignment and USB-C PD cradle |
| `dcleaner/lift_switch.py` | Rear D2F-01FL2 bracket and base openings |
| `dcleaner/geometry.py` | Solid primitives, slots, panel cuts and print offsets |
| `dcleaner/assembly.py` | Assembly order, hardware keepouts and reference exports |
| `dcleaner/exporting.py` | Interference checks and solid export |
| `tools/` | Mesh checks and CAD preview renderer |
| `archive/v5/` through `archive/v17/` | Original standalone revision scripts |

Optional tools:

```bash
python tools/check_mesh.py exports
python -m pip install vtk pillow
python tools/check_triangle_intersections.py exports
python tools/render_preview.py exports
```

See [V17 mechanical notes](V17-mechanical-notes.md) for the switch, charge-port and physical-fit assumptions. This source generates the CAD files. Firmware for sensing lift, pausing, and resuming was outside the CAD work.
