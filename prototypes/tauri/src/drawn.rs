//! The landmarks, curves and numbers of semi-landmarks as the page has them now. They belong to
//! the page, which draws them, and [`Set::entries`] stays as it was analysed. Here is what it gave
//! last: that is saved, and a page that has to begin anew gets it back.

use std::collections::HashMap;

use modan3_study::{Entry, Mark, Set};

use crate::{Api, GONE, Result, entry};

const NOT_UNDERSTOOD: &str = "these are no landmarks";

/// What is not as it was analysed in a set.
#[derive(Debug, Default, Clone)]
pub(crate) struct Now {
    pub specimens: HashMap<usize, Drawn>,
    /// One for each curve.
    pub counts: Option<Vec<usize>>,
}

/// All landmarks and curves of a specimen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Drawn {
    pub landmarks: Vec<Mark>,
    pub traces: Vec<Vec<[f64; 2]>>,
}

impl Drawn {
    /// Reads what the page sends, and for which set and specimen: little-endian f64, first the
    /// numbers of the set, of the specimen, of its landmarks, of its curves and of the points of
    /// each curve, then the coordinates as [`coordinates`] writes them. As JSON some would not come
    /// as they were, and an absent landmark could not be told from one that is still to be placed.
    fn read(numbers: &[f64]) -> Option<(u64, usize, Vec<usize>, &[f64])> {
        let (head, rest) = numbers.split_first_chunk::<4>()?;
        let whole = |v: f64| {
            let fits = v.fract() == 0.0 && (0.0..=u32::MAX.into()).contains(&v);
            fits.then_some(v as u32)
        };
        let [set, specimen, landmarks, curves] = head.map(whole);
        let (lengths, rest) = rest.split_at_checked(curves? as usize)?;
        let mut all = vec![landmarks? as usize];
        for length in lengths {
            all.push(whole(*length)? as usize);
        }
        Some((set?.into(), specimen? as usize, all, rest))
    }

    /// With as many landmarks and points of each curve as `lengths` says.
    fn new(set: &Set, old: &Entry, lengths: &[usize], numbers: &[f64]) -> Option<Self> {
        let (landmarks, lengths) = lengths.split_first()?;
        let traces: Vec<usize> = old.traces.iter().map(Vec::len).collect();
        let listed = set.landmarks.is_empty() || *landmarks == set.landmarks.len();
        // Nobody can add or remove points of a curve.
        if !listed || lengths != traces {
            return None;
        }
        let points: usize = traces.iter().sum();
        let size = landmarks.checked_mul(set.dimension)?;
        if numbers.len() != size.checked_add(2 * points)? {
            return None;
        }
        let (marks, points) = numbers.split_at(size);
        if !points.iter().all(|v| v.is_finite()) {
            return None;
        }
        let mark = |at: &[f64]| match at {
            [first, ..] if first.is_nan() => Some(Mark::Open),
            [first, ..] if first.is_infinite() => Some(Mark::Absent),
            _ if !at.iter().all(|v| v.is_finite()) => None,
            [x, y] => Some(Mark::At([*x, *y, 0.0])),
            [x, y, z] => Some(Mark::At([*x, *y, *z])),
            _ => None,
        };
        let landmarks: Option<Vec<Mark>> = marks.chunks(set.dimension).map(mark).collect();
        let mut points = points.as_chunks::<2>().0.iter().copied();
        Some(Self {
            landmarks: landmarks?,
            traces: (traces.iter())
                .map(|n| points.by_ref().take(*n).collect())
                .collect(),
        })
    }

    fn is_of(&self, entry: &Entry) -> bool {
        (&self.landmarks, &self.traces) == (&entry.landmarks, &entry.traces)
    }
}

/// None of these waits for the disk.
impl Api {
    /// Takes over the landmarks and curves of a specimen, see [`Drawn::read`], and saves them. The
    /// page calls it after every change, but for each specimen not before it has been answered. An
    /// error is for the user.
    pub fn keep_marks(&self, bytes: &[u8]) -> Result<()> {
        let (numbers, rest) = bytes.as_chunks::<8>();
        let numbers: Vec<f64> = numbers.iter().map(|b| f64::from_le_bytes(*b)).collect();
        let read = Drawn::read(&numbers).filter(|_| rest.is_empty());
        let (id, specimen, lengths, numbers) = read.ok_or(NOT_UNDERSTOOD)?;
        let mut state = self.state();
        let set = state.set(id).ok_or(GONE)?;
        let old = entry(&set, specimen)?;
        let drawn = Drawn::new(&set, old, &lengths, numbers).ok_or(NOT_UNDERSTOOD)?;
        set.keep_marks(specimen, &drawn.landmarks, &drawn.traces)?;
        let now = &mut state.now.entry(id).or_default().specimens;
        if drawn.is_of(old) {
            now.remove(&specimen);
        } else {
            now.insert(specimen, drawn);
        }
        Ok(())
    }

    /// The same for the numbers of semi-landmarks, one for each curve of a set.
    pub fn keep_counts(&self, id: u64, counts: Vec<usize>) -> Result<()> {
        let mut state = self.state();
        let set = state.set(id).ok_or(GONE)?;
        if counts.len() != set.curves.len() {
            return Err("no such curves".into());
        }
        set.keep_counts(&counts)?;
        let analysed = set.curves.iter().zip(&counts).all(|(c, n)| c.count == *n);
        state.now.entry(id).or_default().counts = (!analysed).then_some(counts);
        Ok(())
    }
}

/// Little-endian f64: the landmarks of every specimen as they are now, each with as many
/// coordinates as the set has dimensions, then both coordinates of every point of the curves,
/// specimen after specimen. A landmark still to be placed is not a number, an absent one is
/// infinite. After that the same again as it was analysed, of the specimens that are different now.
pub(crate) fn coordinates(set: &Set, now: Option<&Now>) -> Vec<u8> {
    let own = |i: usize| now.and_then(|now| now.specimens.get(&i));
    let mut out = Vec::new();
    let all = set.entries.iter().enumerate();
    let shapes = all.clone().map(|(i, e)| match own(i) {
        Some(drawn) => (&drawn.landmarks, &drawn.traces),
        None => (&e.landmarks, &e.traces),
    });
    let changed = all.filter(|(i, _)| own(*i).is_some());
    write(set.dimension, shapes, &mut out);
    write(
        set.dimension,
        changed.map(|(_, e)| (&e.landmarks, &e.traces)),
        &mut out,
    );
    out
}

fn write<'a>(
    dimension: usize,
    shapes: impl Iterator<Item = (&'a Vec<Mark>, &'a Vec<Vec<[f64; 2]>>)> + Clone,
    out: &mut Vec<u8>,
) {
    for mark in shapes.clone().flat_map(|(landmarks, _)| landmarks) {
        let at = match mark {
            Mark::At(at) => *at,
            Mark::Open => [f64::NAN; 3],
            Mark::Absent => [f64::INFINITY; 3],
        };
        for v in &at[..dimension] {
            out.extend(v.to_le_bytes());
        }
    }
    for v in shapes.flat_map(|(_, traces)| traces).flatten().flatten() {
        out.extend(v.to_le_bytes());
    }
}
