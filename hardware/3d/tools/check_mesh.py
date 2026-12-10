"""Check STL closure, winding, scale, and corresponding STEP solids."""

from argparse import ArgumentParser
from pathlib import Path
import numpy as np
import cadquery as cq
from OCP.BOPAlgo import BOPAlgo_CheckerSI
from OCP.TopTools import TopTools_ListOfShape


def run(root):
    for file in sorted(root.glob('*.stl')):
        with file.open('rb') as stream:
            stream.seek(80)
            count = int.from_bytes(stream.read(4), 'little')
            dtype = [('normal','<f4',(3,)),('points','<f4',(3,3)),('attr','<u2')]
            data = np.fromfile(stream,dtype=dtype)
        assert len(data)==count,file
        coords=data['points'].astype(float)
        vertices, ids=np.unique(np.round(coords.reshape(-1,3),5),axis=0,return_inverse=True)
        faces=ids.reshape(-1,3)
        assert len(np.unique(np.sort(faces,axis=1),axis=0))==count,file
        edge_pairs=faces[:,[0,1,1,2,2,0]].reshape(-1,2)
        _, edge_ids, repeats=np.unique(np.sort(edge_pairs,axis=1),axis=0,
                                       return_inverse=True,return_counts=True)
        assert np.all(repeats==2),(file,np.unique(repeats,return_counts=True))
        assert np.all(np.bincount(edge_ids,np.sign(edge_pairs[:,1]-edge_pairs[:,0]))==0),file
        normals=np.cross(coords[:,1]-coords[:,0],coords[:,2]-coords[:,0])
        assert np.all(np.linalg.norm(normals,axis=1)>1e-10),file
        assert np.all(np.einsum('ij,ij->i',normals,data['normal'])>0),file
        volume=np.einsum('ij,ij->',coords[:,0],normals)/6
        assert volume>0,file
        solid=cq.importers.importStep(str(file.with_suffix('.step'))).val()
        bbox=solid.BoundingBox()
        assert np.max(np.abs(np.ptp(vertices,axis=0)-[bbox.xlen,bbox.ylen,bbox.zlen]))<0.08,file
        assert abs(vertices[:,2].min())<1e-4,file
        assert abs(volume-solid.Volume())/solid.Volume()<0.006,file
        if file.stem.startswith(('base_', 'top_base_')):
            args=TopTools_ListOfShape()
            args.Append(solid.wrapped)
            checker=BOPAlgo_CheckerSI()
            checker.SetArguments(args)
            checker.SetLevelOfCheck(9)
            checker.Perform()
            assert not checker.HasErrors() and not checker.HasWarnings(),file
            assert checker.DS().Interferences().IsEmpty(),file
        print(f'{file.name}: {count} triangles, closed and consistently oriented, {volume:.1f} mm³')


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("directory", nargs="?", type=Path, default=Path("exports"))
    run(parser.parse_args().directory)
