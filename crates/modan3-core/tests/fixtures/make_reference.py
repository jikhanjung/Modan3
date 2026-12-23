"""Regenerates phacops_flat_modan2.txt with Modan2's own code.

Set HOME to an empty directory first, so that Modan2 cannot touch a real library:
HOME=$(mktemp -d) QT_QPA_PLATFORM=offscreen ~/venv/Modan2/bin/python make_reference.py \\
    <Modan2 checkout> phacops_flat.tps phacops_flat_modan2.txt
"""

import sys, os
sys.path.insert(0, sys.argv[1])
src, out = sys.argv[2], sys.argv[3]
from peewee import SqliteDatabase
import MdModel as m, MdStatistics as st
db = SqliteDatabase(':memory:')
models = [m.MdDataset, m.MdObject, m.MdImage, m.MdThreeDModel, m.MdAnalysis]
db.bind(models); db.connect(); db.create_tables(models)
from components.formats.tps import TPS
t = TPS(src, 'x')
ds = m.MdDataset.create(dataset_name='x', dimension=t.dimension)
for i, name in enumerate(t.object_name_list):
    o = m.MdObject(object_name=name, dataset=ds, sequence=i+1)
    o.landmark_list = [list(p) for p in t.landmark_data[name]]
    o.pack_landmark(); o.save()
objs = list(ds.object_list.order_by(m.MdObject.sequence))
for o in objs: o.unpack_landmark()
cs = [o.get_centroid_size() for o in objs]
ops = m.MdDatasetOps(ds)
assert ops.procrustes_superimposition()
import numpy as np
X = [[list(p) for p in o.landmark_list] for o in ops.object_list]
flat = np.array(X, float).reshape(len(X), -1)
r = st.do_pca_analysis(X)
with open(out, 'w', newline='\n') as f:
    f.write('# Computed by Modan2 0.2.4 (6a296c7) from phacops_flat.tps\n')
    f.write('specimens %d dim %d landmarks %d\n' % (len(objs), t.dimension, len(X[0])))
    f.write('centroid_sizes ' + ' '.join(repr(float(v)) for v in cs) + '\n')
    f.write('eigenvalues ' + ' '.join(repr(float(v)) for v in r['eigenvalues'][:20]) + '\n')
    f.write('distances_to_first ' + ' '.join(repr(float(np.linalg.norm(flat[0]-x))) for x in flat) + '\n')
    f.write('abs_pc1_scores ' + ' '.join(repr(abs(float(s[0]))) for s in r['scores']) + '\n')
