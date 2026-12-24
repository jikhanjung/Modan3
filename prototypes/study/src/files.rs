//! Pictures and models, read when a screen wants to show them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use image::{ImageReader, RgbaImage, imageops};
use modan3_core::Error;
use modan3_core::mesh::Mesh;
use modan3_demo::Form;

use crate::Region;

/// A picture, not loaded.
#[derive(Debug, Clone)]
pub struct Picture {
    /// Width and height. Landmarks are in these pixels.
    pub size: [usize; 2],
    source: Source,
}

#[derive(Debug, Clone)]
enum Source {
    Invented(Form),
    File(PathBuf),
    #[cfg(test)]
    Blank,
}

/// A model, not loaded unless it was opened by itself.
#[derive(Debug, Clone)]
pub enum Model {
    Invented(Form),
    File(PathBuf),
    Loaded(Arc<Mesh>),
}

impl Picture {
    pub(crate) fn invented(form: Form, size: [usize; 2]) -> Self {
        let source = Source::Invented(form);
        Self { size, source }
    }

    /// A file whose size is still to be found out with [`Picture::looked_at`].
    pub(crate) fn unread(path: PathBuf) -> Self {
        let source = Source::File(path);
        Self {
            size: [0, 0],
            source,
        }
    }

    /// Follows a folder that has got another name.
    pub(crate) fn follow(&mut self, old: &Path, new: &Path) {
        if let Source::File(path) = &mut self.source {
            follow(path, old, new);
        }
    }

    /// Reads only the size. The orientation that a camera notes in its files does not count:
    /// Modan2 ignores it as well, so the landmarks are in the pixels as they are stored.
    pub(crate) fn looked_at(mut self) -> Result<Self, String> {
        if let Source::File(path) = &self.source {
            let size = reader(path)?
                .into_dimensions()
                .map_err(|e| unreadable(&e))?;
            self.size = [size.0 as usize, size.1 as usize];
        }
        if self.size.contains(&0) {
            return Err("그림의 크기가 0입니다.".to_owned());
        }
        Ok(self)
    }

    #[cfg(test)]
    pub(crate) fn blank(size: [usize; 2]) -> Self {
        let source = Source::Blank;
        Self { size, source }
    }

    /// Whether [`Picture::part`] can leave out what is around the specimen.
    pub fn can_be_cut(&self) -> bool {
        matches!(self.source, Source::Invented(_))
    }

    /// All of it, reduced so that no side is longer than `limit`: size and RGBA pixels.
    pub fn whole(&self, limit: usize) -> Result<([usize; 2], Vec<u8>), String> {
        let edge = self.size.map(|v| v as f64);
        let factor = (limit as f64 / edge[0].max(edge[1])).min(1.0);
        let size = edge.map(|v| ((v * factor).round() as usize).max(1));
        Ok((size, self.part([[0.0; 2], edge], size, false)?))
    }

    /// The part between two corners as RGBA of `size`, transparent beyond the edges of the
    /// picture. With `cut` also around the specimen, if that is known.
    pub fn part(&self, region: Region, size: [usize; 2], cut: bool) -> Result<Vec<u8>, String> {
        let [low, high] = region;
        let mut out = vec![0; 4 * size[0] * size[1]];
        let scale = [0, 1].map(|k| size[k] as f64 / (high[k] - low[k]));
        // Where the picture begins and ends in the result.
        let place = |k: usize, at: f64| {
            let at = ((at - low[k]) * scale[k]).round();
            at.clamp(0.0, size[k] as f64) as usize
        };
        let from = [0, 1].map(|k| place(k, 0.0));
        let to = [0, 1].map(|k| place(k, self.size[k] as f64));
        let inner = [0, 1].map(|k| to[k].saturating_sub(from[k]));
        if inner.contains(&0) || !scale.iter().all(|s| s.is_finite()) {
            return Ok(out);
        }
        // The same part in pixels of the picture.
        let start = [0, 1].map(|k| (low[k].max(0.0).round() as usize).min(self.size[k] - 1));
        let end = [0, 1].map(|k| (high[k].round() as usize).clamp(start[k] + 1, self.size[k]));
        let wide = [0, 1].map(|k| end[k] - start[k]);
        let part = self.pixels(start, wide, inner, cut)?;
        for (j, row) in part.chunks_exact(4 * inner[0]).enumerate() {
            let at = 4 * ((from[1] + j) * size[0] + from[0]);
            out[at..at + row.len()].copy_from_slice(row);
        }
        Ok(out)
    }

    /// A part that lies on the picture, enlarged or reduced to `size`.
    fn pixels(
        &self,
        start: [usize; 2],
        wide: [usize; 2],
        size: [usize; 2],
        cut: bool,
    ) -> Result<Vec<u8>, String> {
        let short = |v: [usize; 2]| v.map(|v| v as u32);
        let [[x, y], [w, h], [across, down]] = [start, wide, size].map(short);
        match &self.source {
            Source::Invented(form) => {
                // Drawn as large as it is needed, so that nothing has to be reduced.
                let factor = f64::from(across) / f64::from(w);
                let whole = self
                    .size
                    .map(|v| (v as f64 * factor).round().max(1.0) as usize);
                let form = form.scaled(factor);
                let all = if cut {
                    form.cutout(whole)
                } else {
                    form.picture(whole)
                };
                let first = start.map(|v| (v as f64 * factor).round() as usize);
                let mut out = Vec::with_capacity(4 * size[0] * size[1]);
                for j in 0..size[1] {
                    let j = (first[1] + j).min(whole[1] - 1);
                    for i in 0..size[0] {
                        let at = 4 * (j * whole[0] + (first[0] + i).min(whole[0] - 1));
                        out.extend(&all[at..at + 4]);
                    }
                }
                Ok(out)
            }
            Source::File(path) => {
                let all = reader(path)?.decode().map_err(|e| unreadable(&e))?;
                // Someone may have exchanged the file since its size was read.
                if [all.width(), all.height()] != short(self.size) {
                    return Err("그림 파일이 바뀌었습니다.".to_owned());
                }
                let part: RgbaImage = if [w, h] == [all.width(), all.height()] {
                    all.into_rgba8()
                } else {
                    all.crop_imm(x, y, w, h).into_rgba8()
                };
                Ok(if [w, h] == [across, down] {
                    part
                } else if across <= w && down <= h {
                    imageops::thumbnail(&part, across, down)
                } else {
                    imageops::resize(&part, across, down, imageops::FilterType::Triangle)
                }
                .into_raw())
            }
            #[cfg(test)]
            Source::Blank => Ok([0, 0, 0, 255].repeat(size[0] * size[1])),
        }
    }
}

impl Model {
    pub fn mesh(&self) -> Result<Arc<Mesh>, String> {
        match self {
            Self::Invented(form) => Ok(Arc::new(form.mesh(320))),
            Self::File(path) => read_mesh(path).map(Arc::new),
            Self::Loaded(mesh) => Ok(mesh.clone()),
        }
    }

    /// See [`Picture::follow`].
    pub(crate) fn follow(&mut self, old: &Path, new: &Path) {
        if let Self::File(path) = self {
            follow(path, old, new);
        }
    }
}

fn follow(path: &mut PathBuf, old: &Path, new: &Path) {
    if let Ok(rest) = path.strip_prefix(old) {
        *path = new.join(rest);
    }
}

fn reader(path: &Path) -> Result<ImageReader<std::io::BufReader<std::fs::File>>, String> {
    // By its content: Modan2 kept the name even if that was wrong.
    ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|e| io_problem(&e))
}

fn unreadable(e: &image::ImageError) -> String {
    match e {
        image::ImageError::IoError(e) => io_problem(e),
        image::ImageError::Unsupported(_) => "읽을 수 없는 그림 형식입니다.".to_owned(),
        image::ImageError::Limits(_) => "그림이 너무 큽니다.".to_owned(),
        _ => "그림 파일이 손상되었습니다.".to_owned(),
    }
}

fn io_problem(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "파일이 없습니다.".to_owned(),
        std::io::ErrorKind::PermissionDenied => "읽을 권한이 없습니다.".to_owned(),
        std::io::ErrorKind::UnexpectedEof => "파일이 중간에 끝났습니다.".to_owned(),
        _ => format!("읽을 수 없습니다. ({e})"),
    }
}

/// An error is for the user.
pub(crate) fn read_mesh(path: &Path) -> Result<Mesh, String> {
    let kind = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    if matches!(kind.as_deref(), Some("ply" | "stl")) {
        return Err("PLY와 STL 모델은 아직 열지 못합니다.".to_owned());
    }
    let bytes = std::fs::read(path).map_err(|e| io_problem(&e))?;
    let mesh = Mesh::from_obj(&String::from_utf8_lossy(&bytes)).map_err(|e| match &e {
        Error::Parse { line, .. } => format!("{line}번째 줄이 OBJ 형식에 맞지 않습니다."),
        Error::Invalid(why) if why.contains("no faces") => "면이 없습니다.".to_owned(),
        Error::Invalid(why) if why.contains("vertex") => {
            "없는 꼭짓점을 쓰는 면이 있습니다.".to_owned()
        }
        Error::Invalid(why) if why.contains("finite") => "숫자가 아닌 좌표가 있습니다.".to_owned(),
        _ => format!("3D 모델로 쓸 수 없습니다. ({e})"),
    })?;
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4 x 3 pixels, red to the right and green downwards.
    fn small(name: &str) -> PathBuf {
        let path = crate::shelf::tests::folder(name).join("작은 그림.png");
        let image = RgbaImage::from_fn(4, 3, |x, y| {
            image::Rgba([60 * x as u8, 80 * y as u8, 7, 255])
        });
        image.save(&path).unwrap();
        path
    }

    #[test]
    fn a_part_of_a_file_lands_where_it_belongs() {
        let path = small("part");
        let picture = Picture::unread(path.clone()).looked_at().unwrap();
        assert_eq!(picture.size, [4, 3]);
        let pixel = |all: &[u8], i: usize| [all[4 * i], all[4 * i + 1], all[4 * i + 3]];
        let one = picture
            .part([[2.0, 1.0], [4.0, 3.0]], [2, 2], false)
            .unwrap();
        assert_eq!(
            [0, 1, 2, 3].map(|i| pixel(&one, i)),
            [
                [120, 80, 255],
                [180, 80, 255],
                [120, 160, 255],
                [180, 160, 255]
            ]
        );
        // One pixel beyond the edges on every side, twice as large.
        let wide = picture
            .part([[-1.0, -1.0], [5.0, 4.0]], [12, 10], false)
            .unwrap();
        assert_eq!(wide.len(), 4 * 120);
        let at = |x: usize, y: usize| pixel(&wide, y * 12 + x);
        assert_eq!(
            [at(1, 1)[2], at(2, 2)[2], at(9, 7)[2], at(10, 7)[2]],
            [0, 255, 255, 0]
        );
        assert_eq!(at(2, 2)[..2], [0, 0]);
        assert_eq!(at(9, 7)[..2], [180, 160]);
        let away = picture
            .part([[9.0, 9.0], [12.0, 12.0]], [3, 3], false)
            .unwrap();
        assert!(away.iter().all(|v| *v == 0));

        assert_eq!(picture.whole(100).unwrap().0, [4, 3]);
        let (size, pixels) = picture.whole(2).unwrap();
        assert_eq!((size, pixels.len()), ([2, 2], 16));

        std::fs::write(&path, b"no picture").unwrap();
        assert!(picture.whole(100).is_err() && Picture::unread(path).looked_at().is_err());
    }

    #[test]
    fn an_invented_part_is_the_same_as_in_the_whole() {
        let form = modan3_demo::specimens()[0].form;
        let picture = Picture::invented(form, [900, 1100]);
        let (size, all) = picture.whole(550).unwrap();
        assert_eq!(size, [450, 550]);
        let part = picture
            .part([[200.0, 300.0], [400.0, 500.0]], [100, 100], false)
            .unwrap();
        for (x, y) in [(0, 0), (50, 20), (99, 99)] {
            let [a, b] = [4 * (y * 100 + x), 4 * ((y + 150) * 450 + x + 100)];
            assert_eq!(part[a..a + 4], all[b..b + 4]);
        }
    }
}
