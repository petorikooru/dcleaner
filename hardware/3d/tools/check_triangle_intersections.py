"""Check intersections between disjoint STL triangles."""

from argparse import ArgumentParser
from pathlib import Path
import vtk
import numpy as np
from vtk.util.numpy_support import vtk_to_numpy


def run(root):
    for f in sorted(root.glob('*.stl')):
        reader=vtk.vtkSTLReader()
        reader.SetFileName(str(f))
        reader.Update()
        mesh=reader.GetOutput()
        points=vtk_to_numpy(mesh.GetPoints().GetData())
        faces=vtk_to_numpy(mesh.GetPolys().GetConnectivityArray()).reshape(-1,3)
        triangles=points[faces].astype(float)
        lower=triangles.min(axis=1)
        upper=triangles.max(axis=1)
        for i,(lo,hi) in enumerate(zip(lower,upper)):
            js=np.flatnonzero(np.all((upper[i+1:]>=lo)&(lower[i+1:]<=hi),axis=1))+i+1
            if not len(js):
                continue
            js=js[~np.any(faces[js,:,None]==faces[i,None,:],axis=(1,2))]
            for j in js:
                assert not vtk.vtkTriangle.TrianglesIntersect(*triangles[i],*triangles[j]),(f,i,j)
        print(f'{f.name}: no intersections between triangles that do not share a vertex.')


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("directory", nargs="?", type=Path, default=Path("exports"))
    run(parser.parse_args().directory)
