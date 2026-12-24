//! Traced curves and the semi-landmarks derived from them.

use crate::error::{Error, Result};
use crate::shape::Points;

/// More semi-landmarks than any curve needs. A larger number is a mistake or a damaged
/// file, and would only exhaust the memory.
pub const MAX_SEMI_LANDMARKS: usize = 10_000;

/// Resamples a traced polyline to `n` points equally spaced along its length.
///
/// An open curve keeps both ends. A closed one joins its last point to its first
/// and does not repeat the start.
pub fn resample(trace: &Points, n: usize, closed: bool) -> Result<Points> {
    if trace.len() < 2 {
        return Err(Error::invalid("a curve needs at least 2 traced points"));
    }
    check_count(n)?;
    let mut points: Vec<&[f64]> = trace.iter().collect();
    if closed {
        points.push(points[0]);
    }
    let mut along = vec![0.0];
    let mut total = 0.0;
    for w in points.windows(2) {
        total += distance(w[0], w[1]);
        along.push(total);
    }
    if !total.is_finite() || total <= 0.0 {
        return Err(Error::invalid("the curve has no length"));
    }
    let gaps = if closed { n } else { n - 1 } as f64;
    let mut out = Vec::with_capacity(n * trace.dim());
    let mut seg = 0;
    for i in 0..n {
        let target = total * i as f64 / gaps;
        while seg + 2 < points.len() && along[seg + 1] <= target {
            seg += 1;
        }
        let length = along[seg + 1] - along[seg];
        let t = if length > 0.0 {
            ((target - along[seg]) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        out.extend(
            points[seg]
                .iter()
                .zip(points[seg + 1])
                .map(|(a, b)| a + t * (b - a)),
        );
    }
    Points::new(trace.dim(), out)
}

pub(crate) fn check_count(n: usize) -> Result<()> {
    if (2..=MAX_SEMI_LANDMARKS).contains(&n) {
        Ok(())
    } else {
        Err(Error::invalid(format!(
            "a curve needs from 2 to {MAX_SEMI_LANDMARKS} semi-landmarks"
        )))
    }
}

/// One curve of a specimen together with the dataset-wide semi-landmark count.
#[derive(Debug, Clone, Copy)]
pub struct CurveSpec<'a> {
    pub trace: &'a Points,
    pub count: usize,
    pub closed: bool,
}

/// Fixed landmarks first, then each curve's semi-landmarks in order, so the index
/// of a fixed landmark never changes when curves are added or resized.
pub fn with_semilandmarks(fixed: &Points, curves: &[CurveSpec<'_>]) -> Result<Points> {
    let mut all = fixed.clone();
    for c in curves {
        all.extend(&resample(c.trace, c.count, c.closed)?)?;
    }
    Ok(all)
}

pub(crate) fn distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(p, q)| (p - q).powi(2))
        .sum::<f64>()
        .sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Points {
        Points::new(2, vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]).unwrap()
    }

    #[test]
    fn open_curve_keeps_both_ends() {
        let r = resample(&square(), 7, false).unwrap();
        assert_eq!(r.len(), 7);
        assert_eq!(&r.coords()[..4], &[0.0, 0.0, 0.5, 0.0]);
        assert_eq!(&r.coords()[12..], &[0.0, 1.0]);
    }

    #[test]
    fn closed_curve_does_not_repeat_the_start() {
        let r = resample(&square(), 4, true).unwrap();
        assert_eq!(r, square());
    }

    #[test]
    fn repeated_points_are_harmless() {
        let p = Points::new(2, vec![0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 2.0, 0.0]).unwrap();
        let r = resample(&p, 3, false).unwrap();
        assert_eq!(r.coords(), &[0.0, 0.0, 1.0, 0.0, 2.0, 0.0]);
    }

    #[test]
    fn an_absurd_number_of_points_is_refused() {
        for n in [0, 1, MAX_SEMI_LANDMARKS + 1, usize::MAX] {
            assert!(resample(&square(), n, false).is_err());
        }
    }

    #[test]
    fn a_curve_without_length_is_refused() {
        let p = Points::new(2, vec![1.0, 1.0, 1.0, 1.0]).unwrap();
        assert!(resample(&p, 3, false).is_err());
    }

    #[test]
    fn semilandmarks_follow_the_fixed_ones() {
        let fixed = Points::new(2, vec![9.0, 9.0]).unwrap();
        let trace = square();
        let spec = CurveSpec {
            trace: &trace,
            count: 4,
            closed: true,
        };
        let all = with_semilandmarks(&fixed, &[spec]).unwrap();
        assert_eq!(all.len(), 5);
        assert_eq!(&all.coords()[..2], &[9.0, 9.0]);
    }
}
