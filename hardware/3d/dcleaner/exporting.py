"""Solid validation, interference checks and print export."""

import cadquery as cq
from .dimensions import M7_X, M7_Y, M7_Z
from .geometry import printable


def save_part(name, part, output_dir):
    assert part.isValid() and len(part.Solids())==1,name
    part=printable(part)
    bounds=part.BoundingBox()
    print(f"{name} print bounds {bounds.xlen:.3f} x {bounds.ylen:.3f} x {bounds.zlen:.3f} mm")
    if name.startswith(("base_", "top_base_")):
        assert bounds.xlen<M7_X and bounds.ylen<M7_Y and bounds.zlen<M7_Z
    step_path=output_dir/f"{name}.step"
    cq.exporters.export(part,str(step_path))
    check=cq.importers.importStep(str(step_path)).val()
    assert check.isValid() and len(check.Solids())==1,name
    for dim in ("xmin","xmax","ymin","ymax","zmin","zmax"):
        assert abs(getattr(bounds,dim)-getattr(check.BoundingBox(),dim)) < 0.01,(name,dim)
    cq.exporters.export(part,str(output_dir/f"{name}.stl"),tolerance=0.05,angularTolerance=0.09)


def check_overlaps(reference, others):
    name,part=reference
    for other,solid in others:
        overlap=part.intersect(solid).Volume()
        print(f"{name} / {other} overlap {overlap:.5f} mm³")
        assert overlap<0.01,(name,other,overlap)
