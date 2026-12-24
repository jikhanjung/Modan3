"""Makes `modan2_library/` and `modan2_first.db` with Modan2's own code (0.2.4).

    HOME=$(mktemp -d) PYTHONDONTWRITEBYTECODE=1 ~/venv/Modan2/bin/python make_modan2_library.py ../../../../../Modan2

HOME is replaced because Modan2 creates its folders there when it is imported.
All data are invented.
"""

import json
import os
import shutil
import sqlite3
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
modan2 = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(modan2))
os.chdir(modan2)

import MdModel as mm  # noqa: E402
import MdUtils as mu  # noqa: E402
from peewee_migrate import Router  # noqa: E402
from PIL import Image  # noqa: E402

library = here / "modan2_library"
shutil.rmtree(library, ignore_errors=True)
library.mkdir()
mu.set_data_directory(str(library)) if hasattr(mu, "set_data_directory") else None
storage = library / "data"

mm.set_database_path(str(library / "Modan2.db"))
Router(mm.gDatabase, migrate_dir=str(modan2 / "migrations")).run()

flat = mm.MdDataset(dataset_name="삼엽충", dataset_desc="머리, 2D", dimension=2)
flat.wireframe = "1-2,2-3,3-1,4-9"  # landmark 9 does not exist
flat.polygons = "1-2-3"
flat.baseline = "1,2"
flat.propertyname_str = "Sex,산지,Sex"
flat.set_landmark_names([{"name": "CR1", "desc": "앞쪽 끝"}, {"name": "", "desc": ""}, {"name": "L", "desc": ""}])
flat.set_curve_config(mu.build_curve_config(4, [{"n": 5, "name": "가장자리", "desc": "왼쪽"}, {"n": 3}]))
flat.save()

shapes = []
for i in range(6):
    e = 0.1 * i
    o = mm.MdObject(object_name=f"표본 {i + 1}", dataset=flat, sequence=6 - i)
    o.object_desc = "부서짐" if i == 5 else None
    o.pixels_per_mm = 12.5 if i == 0 else None
    o.landmark_list = [[0.0 + e, 0.1], [10.0, 0.2 * e], [9.7 - e, 8.0 + e], [1 / 3, 7.0 + e * e]]
    o.property_str = f"{'MF'[i % 2]},,x{i}" if i else "F,태백,x0,덤"
    if i < 5:
        o.set_curve_raw(
            {
                "curve1": [[0.0, 0.0], [1.0 + e, 3.0], [1.1 + e, 3.3], [0.5, 7.0 / 3]],
                "curve2": [[10.0, 0.0], [12.0, 4.0 + e], [9.7, 8.0]],
            }
        )
        o.set_curve_anchors({"curve1": [[0.0, 0.0], [0.5, 7.0 / 3]]})
    o.pack_landmark()
    o.save()
    shapes.append(o)
# One landmark is missing, of another only y is known, and the fourth was never placed.
shapes[5].landmark_list = [[0.5, 0.1], [None, None], [None, 8.5]]
shapes[5].pack_landmark()
shapes[5].save()

picture = here / "표본 사진.PNG"
Image.new("RGB", (8, 6), (200, 120, 40)).save(picture, "PNG")
image = shapes[0].add_image(str(picture))
image.save()
picture.unlink()
# An entry whose file is gone.
mm.MdImage.create(object=shapes[1], original_path="C:\\old\\lost.jpg", original_filename="lost.jpg")
# Modan2 keeps the original of a large picture next to the reduced copy.
original = Path(image.get_original_file_path())
original.parent.mkdir(parents=True, exist_ok=True)
Image.new("RGB", (16, 12), (200, 120, 40)).save(original, "PNG")

solid = mm.MdDataset.create(dataset_name="solid", dimension=3, parent=flat)
o = mm.MdObject(object_name="cube", dataset=solid)
o.landmark_list = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.5], [0.0, 1.0, 0.25]]
o.pack_landmark()
o.save()
model = here / "tetra.obj"
model.write_bytes(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 2 3\nf 1 4 2\nf 1 3 4\nf 2 4 3\n")
o.add_threed_model(str(model)).save()
model.unlink()

mm.MdAnalysis.create(analysis_name="PCA", dataset=flat, superimposition_method="procrustes")

# Fixed times, so that the file can be compared; a time zone is not stored.
for table in ("mddataset", "mdobject", "mdanalysis"):
    mm.gDatabase.execute_sql(
        f"UPDATE {table} SET created_at = '2024-03-05 10:20:30.123456', modified_at = '2024-03-06 00:00:00'"
    )
mm.gDatabase.execute_sql("UPDATE mdimage SET exifdatetime = '2012-05-01 12:00:00' WHERE original_filename <> 'lost.jpg'")
# Paths of the machine that made this.
for table in ("mdimage", "mdthreedmodel"):
    mm.gDatabase.execute_sql(
        f"UPDATE {table} SET original_path = 'C:\\photos\\' || original_filename WHERE original_filename <> 'lost.jpg'"
    )

# What Modan2 itself analyses: landmarks, then the semi-landmarks of both curves.
ops = mm.MdDatasetOps(mm.MdDataset.get_by_id(flat.id))
(here / "modan2_library_configurations.json").write_text(
    json.dumps({x.object_name: x.landmark_list for x in ops.object_list}, ensure_ascii=False, indent=1) + "\n",
    encoding="utf-8",
)
mm.gDatabase.execute_sql("VACUUM")
mm.gDatabase.close()

# The oldest schema: only the first migration.
first = here / "modan2_first.db"
first.unlink(missing_ok=True)
mm.set_database_path(str(first))
Router(mm.gDatabase, migrate_dir=str(modan2 / "migrations")).run("001_20240305")
mm.gDatabase.close()
db = sqlite3.connect(first)
now = "2024-03-05 10:20:30"
db.execute("INSERT INTO mddataset (dataset_name, dimension, created_at, modified_at) VALUES ('old', 2, ?, ?)", (now, now))
db.executemany(
    "INSERT INTO mdobject (object_name, landmark_str, dataset_id, created_at, modified_at) VALUES (?, ?, 1, ?, ?)",
    [("a", "1\t2\n3\t4", now, now), ("b", "1, 2\n3, 5", now, now)],
)
db.commit()
db.execute("VACUUM")
db.close()
