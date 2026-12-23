//! What the window asks for: the demo data, their pictures and meshes, and everything that
//! has to be computed. No GUI here. What the user changes is kept by the page.

use modan3_core::Error;
use modan3_core::curve::resample;
use modan3_core::efa::Efa;
use modan3_core::mesh::Mesh;
use modan3_core::shape::Points;
use modan3_core::warp::{Grid, Warp};
use modan3_demo::{
    CURVES, Entry, Form, GROUPS, Kind, LANDMARK_NAMES, PICTURE, Study, points, specimens, strokes,
};
use serde::{Deserialize, Serialize};

mod space;
pub use space::{Plot, PlotRequest, Shape, ShapeRequest};

type Result<T> = std::result::Result<T, String>;

pub struct Api {
    study: Study,
    scans: Vec<Scan>,
    /// The last scan is the file given at the start.
    file: bool,
    notice: Option<String>,
}

struct Scan {
    name: String,
    mesh: Mesh,
    centre: [f64; 3],
    radius: f64,
    landmarks: Vec<[f64; 3]>,
}

#[derive(Serialize)]
pub struct Overview<'a> {
    picture: [usize; 2],
    groups: [&'a str; 3],
    landmark_names: [(&'a str, &'a str); 18],
    strokes: Vec<Vec<usize>>,
    curves: [(&'a str, usize); 2],
    explained: &'a [f64],
    mean: &'a [[f64; 2]],
    photos: Vec<Photo<'a>>,
    scans: Vec<ScanInfo<'a>>,
    file: bool,
    /// Why the file given at the start could not be opened.
    notice: Option<&'a str>,
}

#[derive(Serialize)]
struct Photo<'a> {
    name: &'a str,
    group: usize,
    locality: &'a str,
    photograph: bool,
    /// Width and height of the middle part of the picture that holds the specimen.
    frame: [f64; 2],
    landmarks: &'a [Option<[f64; 2]>],
    /// As traced: the curves of [`CURVES`], then the closed outline of the body.
    traces: Vec<Vec<[f64; 2]>>,
    size: Option<f64>,
    analysed: bool,
}

#[derive(Serialize)]
struct ScanInfo<'a> {
    name: &'a str,
    centre: [f64; 3],
    radius: f64,
    triangles: usize,
    landmarks: &'a [[f64; 3]],
    size: Option<f64>,
}

/// A specimen as it stands after the user's changes.
#[derive(Deserialize)]
pub struct Draft {
    landmarks: Vec<Option<Vec<f64>>>,
    /// Open curves, then one closed outline. Empty for a scan.
    traces: Vec<Vec<[f64; 2]>>,
    /// Semi-landmarks of each open curve.
    counts: Vec<usize>,
    harmonics: usize,
    /// Whether to bend a grid to it.
    grid: bool,
}

/// What follows from a [`Draft`].
#[derive(Serialize)]
pub struct Derived {
    semi: Vec<Vec<[f32; 2]>>,
    /// The closed outline again, from its harmonics.
    outline: Vec<[f32; 2]>,
    /// Where the missing landmarks of a photograph probably lie.
    expected: Vec<Option<[f32; 2]>>,
    size: Option<f64>,
    grid: Option<Lattice>,
}

/// A bent grid, light enough to send on every move of the pointer.
#[derive(Serialize)]
pub struct Lattice {
    cells: [usize; 2],
    nodes: Vec<[f32; 2]>,
    area: Vec<f32>,
}

impl From<Grid> for Lattice {
    fn from(g: Grid) -> Self {
        Self {
            cells: g.cells,
            nodes: short(&g.nodes),
            area: g.area.iter().map(|a| rounded(*a, 100.0)).collect(),
        }
    }
}

impl Api {
    /// A file that cannot be read gives a notice for the window: on Windows nobody sees
    /// what a program prints.
    pub fn open(path: Option<&str>) -> Result<Self> {
        let mut scans = specimens()
            .into_iter()
            .take(6)
            .map(|s| Scan::new(s.name, s.form.mesh(300), s.form.landmarks_3d()))
            .collect::<Result<Vec<_>>>()?;
        let mut notice = None;
        if let Some(path) = path {
            let name = file_name(path);
            match read_mesh(path).and_then(|mesh| Scan::new(name.clone(), mesh, Vec::new())) {
                Ok(scan) => scans.push(scan),
                Err(e) => notice = Some(format!("{name} 파일을 열지 못했습니다. {e}")),
            }
        }
        Ok(Self {
            study: Study::new(),
            file: scans.len() > 6,
            scans,
            notice,
        })
    }

    pub fn overview(&self) -> Overview<'_> {
        let photos = self.study.entries.iter().enumerate().map(|(i, e)| Photo {
            name: &e.name,
            group: e.group,
            locality: e.locality,
            photograph: e.kind == Kind::Photograph,
            frame: frame(&e.form),
            landmarks: &e.landmarks,
            traces: [&e.traces[..], &[e.form.outline(PICTURE)]].concat(),
            size: e.centroid_size(),
            analysed: self.study.analysed.contains(&i),
        });
        let scans = self.scans.iter().map(|s| ScanInfo {
            name: &s.name,
            centre: s.centre,
            radius: s.radius,
            triangles: s.mesh.triangles().len(),
            landmarks: &s.landmarks,
            size: size(&s.landmarks.iter().map(|p| p.to_vec()).collect::<Vec<_>>()),
        });
        Overview {
            picture: PICTURE,
            groups: GROUPS,
            landmark_names: LANDMARK_NAMES,
            strokes: strokes(),
            curves: CURVES,
            explained: &self.study.pca.explained,
            mean: &self.study.mean,
            photos: photos.collect(),
            scans: scans.collect(),
            file: self.file,
            notice: self.notice.as_deref(),
        }
    }

    pub fn derive(&self, draft: Draft) -> Result<Derived> {
        let run = || {
            let expected = self.expected(&draft.landmarks);
            let all: Option<Vec<Vec<f64>>> = draft.landmarks.into_iter().collect();
            let closed = draft.traces.get(draft.counts.len());
            let mut semi = Vec::new();
            for (trace, count) in draft.traces.iter().zip(&draft.counts) {
                semi.push(pairs(&resample(&points(trace), *count, false)?));
            }
            let outline = match closed {
                Some(trace) => {
                    let trace = points(trace);
                    // The harmonics do not hold the position.
                    let middle = resample(&trace, 720, true)?.centroid();
                    let drawn = Efa::from_outline(&trace, draft.harmonics)?.outline(360)?;
                    let drawn = pairs(&drawn);
                    drawn
                        .iter()
                        .map(|p| [(p[0] + middle[0]) as f32, (p[1] + middle[1]) as f32])
                        .collect()
                }
                None => Vec::new(),
            };
            let grid = match &all {
                Some(all) if draft.grid => self.own_grid(all, &draft.traces),
                _ => None,
            };
            Ok(Derived {
                semi: semi.iter().map(|s| short(s)).collect(),
                outline,
                expected,
                size: all.as_deref().and_then(size),
                grid,
            })
        };
        run().map_err(|e: modan3_core::Error| e.to_string())
    }

    /// The mean bent to the landmarks that are there shows where the others belong.
    fn expected(&self, landmarks: &[Option<Vec<f64>>]) -> Vec<Option<[f32; 2]>> {
        let mut out = vec![None; landmarks.len()];
        let known = landmarks.iter().zip(&self.study.mean);
        let (from, to): (Vec<[f64; 2]>, Vec<[f64; 2]>) = known
            .filter_map(|(p, mean)| match p.as_deref() {
                Some([x, y]) => Some((*mean, [*x, *y])),
                _ => None,
            })
            .unzip();
        if from.len() == landmarks.len() {
            return out;
        }
        if let Ok(warp) = Warp::new(&points(&from), &points(&to))
            && let Ok(all) = warp.apply(&points(&self.study.mean[..landmarks.len()]))
        {
            for ((slot, at), known) in out.iter_mut().zip(all.iter()).zip(landmarks) {
                if known.is_none() {
                    *slot = Some([at[0] as f32, at[1] as f32]);
                }
            }
        }
        out
    }

    /// The grid on the mean, bent to a specimen where it lies on its picture.
    fn own_grid(&self, landmarks: &[Vec<f64>], traces: &[Vec<[f64; 2]>]) -> Option<Lattice> {
        let entry = Entry {
            name: String::new(),
            group: 0,
            locality: "",
            kind: Kind::LandmarksOnly,
            form: self.study.entries[0].form,
            landmarks: landmarks.iter().map(|p| Some([p[0], p[1]])).collect(),
            traces: traces.iter().take(CURVES.len()).cloned().collect(),
        };
        let shape = entry.configuration()?;
        let mut grid = self.study.grid(&pairs(&shape), 14);
        // The mean has no size: only cells that grew less than the others are smaller.
        let larger = shape.centroid_size() / points(&self.study.mean).centroid_size();
        for area in &mut grid.area {
            *area /= larger * larger;
        }
        Some(grid.into())
    }

    /// The middle part of a photograph, reduced by `factor`, as RGBA. The whole of it has
    /// the size [`PICTURE`] at the factor 1.
    pub fn picture(
        &self,
        photo: usize,
        factor: f64,
        size: [usize; 2],
        cut: bool,
    ) -> Result<Vec<u8>> {
        let entry = self.study.entries.get(photo).ok_or("no such specimen")?;
        if !(factor > 0.0 && factor <= 1.0) || size[0] > PICTURE[0] || size[1] > PICTURE[1] {
            return Err("no such picture".into());
        }
        let form = entry.form.scaled(factor);
        Ok(if cut {
            form.cutout(size)
        } else {
            form.picture(size)
        })
    }

    /// Little-endian: vertex count, index count, then position, normal and hollowness (f32)
    /// of each vertex, then the indices (u32). The mesh is centred and has the radius 1.
    pub fn mesh(&self, scan: usize) -> Result<Vec<u8>> {
        let scan = self.scans.get(scan).ok_or("no such scan")?;
        let indices = scan.mesh.triangles().as_flattened();
        let normals = scan.mesh.normals();
        let hollow = hollows(&scan.mesh, &normals);
        let mut out = Vec::with_capacity(8 + 28 * normals.len() + 4 * indices.len());
        for n in [normals.len(), indices.len()] {
            out.extend((n as u32).to_le_bytes());
        }
        for ((v, n), h) in scan.mesh.vertices().iter().zip(&normals).zip(hollow) {
            let at = [0, 1, 2].map(|k| (v[k] - scan.centre[k]) / scan.radius);
            for c in at.iter().chain(n) {
                out.extend((*c as f32).to_le_bytes());
            }
            out.extend(h.to_le_bytes());
        }
        for i in indices {
            out.extend(i.to_le_bytes());
        }
        Ok(out)
    }

    /// Where a ray meets a scan. The ray is given for the mesh as [`Api::mesh`] sends it,
    /// the answer is in the units of the scan.
    pub fn pick(&self, scan: usize, origin: [f64; 3], direction: [f64; 3]) -> Option<[f64; 3]> {
        let scan = self.scans.get(scan)?;
        let origin = [0, 1, 2].map(|k| origin[k] * scan.radius + scan.centre[k]);
        let direction = direction.map(|v| v * scan.radius);
        scan.mesh.pick(origin, direction).map(|h| h.point)
    }
}

impl Scan {
    fn new(name: String, mesh: Mesh, landmarks: Vec<[f64; 3]>) -> Result<Self> {
        let (centre, radius) = bounds(&mesh);
        let far = centre.iter().fold(0.0_f64, |far, v| far.max(v.abs()));
        // Smaller than that is what rounding leaves of one place.
        if !(radius.is_finite() && radius > 1e-12 * far) {
            return Err("모델의 크기가 없거나 너무 큽니다.".into());
        }
        Ok(Self {
            name,
            mesh,
            centre,
            radius,
            landmarks,
        })
    }
}

/// Centre and radius of what is seen: some files also hold vertices that no face uses.
fn bounds(mesh: &Mesh) -> ([f64; 3], f64) {
    let used = || {
        let corners = mesh.triangles().as_flattened().iter();
        corners.map(|i| mesh.vertices()[*i as usize])
    };
    let end = |k: usize, pick: fn(f64, f64) -> f64| used().map(|v| v[k]).reduce(pick);
    let centre = [0, 1, 2].map(|k| {
        let (low, high) = (end(k, f64::min), end(k, f64::max));
        low.zip(high).map_or(f64::NAN, |(a, b)| (a + b) / 2.0)
    });
    let from_centre = |v: [f64; 3]| (0..3).map(|k| (v[k] - centre[k]).powi(2)).sum::<f64>();
    (centre, used().map(from_centre).fold(0.0, f64::max).sqrt())
}

fn read_mesh(path: &str) -> Result<Mesh> {
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "파일이 없습니다.".to_owned(),
        std::io::ErrorKind::PermissionDenied => "읽을 권한이 없습니다.".to_owned(),
        _ => format!("읽을 수 없습니다. ({e})"),
    })?;
    Mesh::from_obj(&String::from_utf8_lossy(&bytes)).map_err(|e| match &e {
        Error::Parse { line, .. } => format!("{line}번째 줄이 OBJ 형식에 맞지 않습니다."),
        Error::Invalid(why) if why.contains("no faces") => "면이 없습니다.".to_owned(),
        Error::Invalid(why) if why.contains("vertex") => {
            "없는 꼭짓점을 쓰는 면이 있습니다.".to_owned()
        }
        Error::Invalid(why) if why.contains("finite") => "숫자가 아닌 좌표가 있습니다.".to_owned(),
        _ => format!("3D 모델로 쓸 수 없습니다. ({e})"),
    })
}

fn file_name(path: &str) -> String {
    let name = std::path::Path::new(path).file_name();
    name.map_or(path.into(), |n| n.to_string_lossy().into_owned())
}

/// How far each vertex lies below its neighbours, in edge lengths: furrows are shaded
/// darker, as light from all sides would leave them.
fn hollows(mesh: &Mesh, normals: &[[f64; 3]]) -> Vec<f32> {
    let vertices = mesh.vertices();
    let edges = || {
        let sides = |t: &[u32; 3]| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]];
        mesh.triangles()
            .iter()
            .flat_map(sides)
            .map(|e| e.map(|i| i as usize))
    };
    let mut count = vec![1e-9_f64; vertices.len()];
    let mut depth = vec![0.0; vertices.len()];
    for [a, b] in edges() {
        let step = [0, 1, 2].map(|k| vertices[b][k] - vertices[a][k]);
        let length = step.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
        let up = |n: [f64; 3]| (0..3).map(|k| n[k] * step[k]).sum::<f64>() / length;
        depth[a] += up(normals[a]);
        depth[b] -= up(normals[b]);
        count[a] += 1.0;
        count[b] += 1.0;
    }
    for (d, n) in depth.iter_mut().zip(&count) {
        *d /= n;
    }
    // A scan is rough at the scale of its triangles.
    for _ in 0..3 {
        let mut sum = depth.clone();
        for [a, b] in edges() {
            sum[a] += depth[b];
            sum[b] += depth[a];
        }
        for ((d, s), n) in depth.iter_mut().zip(sum).zip(&count) {
            *d = s / (1.0 + n);
        }
    }
    depth.into_iter().map(|d| d as f32).collect()
}

/// Around everything that is drawn on a photograph, with a little room.
fn frame(form: &Form) -> [f64; 2] {
    let all = [form.landmarks(PICTURE), form.outline(PICTURE)].concat();
    [0, 1].map(|k| {
        let middle = PICTURE[k] as f64 / 2.0;
        let reach = all.iter().map(|p| (p[k] - middle).abs());
        (2.16 * reach.fold(0.0, f64::max)).min(PICTURE[k] as f64)
    })
}

/// Centroid size. One point has none.
fn size(landmarks: &[Vec<f64>]) -> Option<f64> {
    if landmarks.len() < 2 {
        return None;
    }
    let dimension = landmarks.first()?.len();
    let all = Points::new(dimension, landmarks.concat()).ok()?;
    Some(all.centroid_size())
}

fn pairs(points: &Points) -> Vec<[f64; 2]> {
    points.iter().map(|p| [p[0], p[1]]).collect()
}

fn short(points: &[[f64; 2]]) -> Vec<[f32; 2]> {
    points.iter().map(|p| p.map(|v| rounded(v, 1e4))).collect()
}

/// Numbers for a drawing are written with few digits.
fn rounded(v: f64, steps: f64) -> f32 {
    ((v * steps).round() / steps) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(api: &Api, photo: usize) -> Draft {
        let e = &api.study.entries[photo];
        Draft {
            landmarks: e.landmarks.iter().map(|p| p.map(|p| p.to_vec())).collect(),
            traces: [&e.traces[..], &[e.form.outline(PICTURE)]].concat(),
            counts: CURVES.map(|c| c.1).to_vec(),
            harmonics: 8,
            grid: true,
        }
    }

    #[test]
    fn curves_size_and_grid_follow_a_draft() {
        let api = Api::open(None).unwrap();
        let mut moved = draft(&api, 0);
        let before = api.derive(draft(&api, 0)).unwrap();
        assert_eq!(before.size, api.study.entries[0].centroid_size());
        let counts: Vec<usize> = before.semi.iter().map(Vec::len).collect();
        assert_eq!(counts, CURVES.map(|c| c.1));
        assert_eq!(before.outline.len(), 360);
        // As much larger as smaller: what the picture adds in size is not shown as growth.
        let area = before.grid.unwrap().area;
        let mean = area.iter().sum::<f32>() / area.len() as f32;
        assert!((mean - 1.0).abs() < 0.1, "{mean}");

        moved.counts = vec![5, 5];
        moved.landmarks[3] = None;
        let after = api.derive(moved).unwrap();
        assert_eq!(after.semi[0].len(), 5);
        assert!(after.size.is_none() && after.grid.is_none());
        // Its true place is not far.
        let [x, y] = after.expected[3].unwrap().map(f64::from);
        let truth = api.study.entries[0].landmarks[3].unwrap();
        assert!((x - truth[0]).hypot(y - truth[1]) < 30.0);
        assert_eq!(after.expected.iter().flatten().count(), 1);
    }

    #[test]
    fn the_outline_from_many_harmonics_lies_on_the_trace() {
        let api = Api::open(None).unwrap();
        let mut fine = draft(&api, 0);
        fine.harmonics = 40;
        let trace = pairs(&resample(&points(&fine.traces[2]), 720, true).unwrap());
        for p in api.derive(fine).unwrap().outline {
            let gap = |q: &[f64; 2]| (q[0] - f64::from(p[0])).hypot(q[1] - f64::from(p[1]));
            assert!(trace.iter().map(gap).fold(f64::INFINITY, f64::min) < 8.0);
        }
    }

    #[test]
    fn a_ray_from_the_front_meets_the_scan_in_its_own_units() {
        let api = Api::open(None).unwrap();
        let at = api.pick(0, [0.0, 0.0, 5.0], [0.0, 0.0, -1.0]).unwrap();
        let scan = &api.scans[0];
        assert!((at[0] - scan.centre[0]).abs() < 1e-9 && at[2] > 0.0);
        assert!(api.pick(0, [3.0, 0.0, 5.0], [0.0, 0.0, -1.0]).is_none());
        assert!(api.pick(99, [0.0; 3], [1.0; 3]).is_none());
    }

    #[test]
    fn the_frame_holds_the_whole_specimen() {
        let api = Api::open(None).unwrap();
        for (i, photo) in api.overview().photos.iter().enumerate() {
            let [w, h] = photo.frame;
            let factor = (80.0 / w).min(90.0 / h);
            let bytes = api.picture(i, factor, [80, 90], true).unwrap();
            assert_eq!(bytes.len(), 4 * 80 * 90);
            let opaque = |x: usize, y: usize| bytes[4 * (80 * y + x) + 3] > 0;
            assert!(opaque(40, 45), "{i}");
            assert!((0..80).all(|x| !opaque(x, 0) && !opaque(x, 89)), "{i}");
            assert!((0..90).all(|y| !opaque(0, y) && !opaque(79, y)), "{i}");
        }
        assert!(api.picture(60, 0.1, [80, 90], false).is_err());
        assert!(api.picture(0, 0.1, [8000, 90], false).is_err());
    }

    #[test]
    fn a_file_that_cannot_be_read_gives_a_notice() {
        let api = Api::open(Some("somewhere/missing.obj")).unwrap();
        let notice = api.notice.unwrap();
        assert!(
            !api.file && notice.starts_with("missing.obj 파일을"),
            "{notice}"
        );
    }

    #[test]
    fn a_model_without_a_size_is_refused_and_stray_vertices_do_not_count() {
        let scan = |scale: f64, stray: &str| {
            let v = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]]
                .map(|v| v.map(|c| (f64::from(c) * scale).to_string()).join(" "));
            let text = format!("v {}\n{stray}f 1 2 3\nf 1 2 4\n", v.join("\nv "));
            Scan::new(String::new(), Mesh::from_obj(&text).unwrap(), Vec::new())
        };
        let plain = scan(1.0, "\n").ok().unwrap();
        let stray = scan(1.0, "v 5000 5000 5000\n").ok().unwrap();
        assert_eq!((plain.centre, plain.radius), (stray.centre, stray.radius));
        assert!(scan(1e-9, "\n").is_ok() && scan(1e9, "\n").is_ok());
        assert!(scan(0.0, "\n").is_err() && scan(1e200, "\n").is_err());
    }
}
