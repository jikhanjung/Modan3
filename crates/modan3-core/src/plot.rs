//! What a scatter plot of scores needs besides the points.

/// The corners of the convex hull, in order around it, as indices into `points`.
/// Fewer than 3 if the points lie on one line.
pub fn convex_hull(points: &[[f64; 2]]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..points.len())
        .filter(|&i| points[i].iter().all(|v| v.is_finite()))
        .collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (points[a], points[b]);
        // Adding 0 makes 0 of -0, which would be sorted before it.
        let order = |k: usize| (a[k] + 0.0).total_cmp(&(b[k] + 0.0));
        order(0).then(order(1))
    });
    order.dedup_by(|a, b| points[*a] == points[*b]);
    let left_turn = |a: usize, b: usize, c: usize| {
        let ([ax, ay], [bx, by], [cx, cy]) = (points[a], points[b], points[c]);
        (bx - ax) * (cy - ay) - (by - ay) * (cx - ax) > 0.0
    };
    let mut hull: Vec<usize> = Vec::new();
    // The lower side from left to right, then the upper side back.
    for back in [false, true] {
        let start = hull.len();
        let mut add = |i: usize| {
            while hull.len() >= start + 2
                && !left_turn(hull[hull.len() - 2], hull[hull.len() - 1], i)
            {
                hull.pop();
            }
            hull.push(i);
        };
        if back {
            order.iter().rev().for_each(|&i| add(i));
        } else {
            order.iter().for_each(|&i| add(i));
        }
        // The last point of each side is the first of the other.
        if hull.len() > 1 {
            hull.pop();
        }
    }
    hull
}

/// An ellipse that holds `level` (such as 0.9) of a normal distribution with the mean and
/// covariance of the points, as `n` points around it. `None` if they do not spread in two
/// directions.
pub fn ellipse(points: &[[f64; 2]], level: f64, n: usize) -> Option<Vec<[f64; 2]>> {
    let count = points.len() as f64;
    if points.len() < 3 || !(0.0..1.0).contains(&level) {
        return None;
    }
    let mean = [0, 1].map(|k| points.iter().map(|p| p[k]).sum::<f64>() / count);
    let covariance = |a: usize, b: usize| {
        let sum: f64 = points
            .iter()
            .map(|p| (p[a] - mean[a]) * (p[b] - mean[b]))
            .sum();
        sum / (count - 1.0)
    };
    let (xx, xy, yy) = (covariance(0, 0), covariance(0, 1), covariance(1, 1));
    // The Cholesky factor takes a circle to the ellipse.
    let a = xx.sqrt();
    let b = xy / a;
    let c = (yy - b * b).sqrt();
    // What rounding leaves of a line: of the coordinates themselves, then of the difference.
    let noise = |k: usize| 1e-12 * mean[k].abs();
    if !(a > noise(0) && c > noise(1) && c * c > 1e-12 * yy && a.is_finite() && c.is_finite()) {
        return None;
    }
    // The quantile of chi-squared with 2 degrees of freedom.
    let radius = (-2.0 * (1.0 - level).ln()).sqrt();
    let around = (0..n).map(|i| {
        let (sin, cos) = (std::f64::consts::TAU * i as f64 / n as f64).sin_cos();
        let (u, v) = (radius * cos, radius * sin);
        [mean[0] + a * u, mean[1] + b * u + c * v]
    });
    Some(around.collect())
}

/// Round numbers from `low` to `high`, about `count` of them.
pub fn ticks(low: f64, high: f64, count: usize) -> Vec<f64> {
    let rough = (high - low) / count.max(1) as f64;
    if !rough.is_finite() || rough <= 0.0 {
        return Vec::new();
    }
    let power = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * power)
        .find(|s| *s >= 0.75 * rough)
        .unwrap_or(10.0 * power);
    let first = (low / step - 1e-9).ceil();
    let last = (high / step + 1e-9).floor();
    (0..=(last - first).max(-1.0) as i64)
        .map(|i| {
            let k = first + i as f64;
            if k == 0.0 {
                // Never -0, which would be written with its sign.
                0.0
            } else if step < 1.0 {
                // 3 / 10 is written as 0.3, 3 * 0.1 is not.
                k / (1.0 / step).round()
            } else {
                k * step
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    #[test]
    fn the_hull_goes_around_the_points() {
        let square = [
            [0.0, 0.0],
            [1.0, 1.0],
            [0.5, 0.5],
            [1.0, 0.0],
            [0.0, 1.0],
            [0.5, 0.0],
        ];
        assert_eq!(convex_hull(&square), [0, 3, 1, 4]);

        let mut random = Random(5);
        let points: Vec<[f64; 2]> = (0..200).map(|_| [random.next(), random.next()]).collect();
        let zeros = [[-0.0, 1.0], [0.0, 0.0], [0.0, 5.0], [1.0, 0.0]];
        assert_eq!(convex_hull(&zeros), [1, 3, 2]);

        let hull = convex_hull(&points);
        for (k, &a) in hull.iter().enumerate() {
            let (a, b) = (points[a], points[hull[(k + 1) % hull.len()]]);
            for p in &points {
                let side = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
                assert!(side >= -1e-12);
            }
        }
    }

    #[test]
    fn degenerate_points_do_not_break_the_hull() {
        assert!(convex_hull(&[]).is_empty());
        assert_eq!(convex_hull(&[[1.0, 1.0]]), [0]);
        assert_eq!(convex_hull(&[[1.0, 1.0], [1.0, 1.0]]).len(), 1);
        assert_eq!(convex_hull(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]).len(), 2);
        assert_eq!(convex_hull(&[[f64::NAN, 0.0], [1.0, 1.0]]), [1]);
    }

    #[test]
    fn the_ellipse_holds_its_share_of_a_normal_sample() {
        let mut random = Random(11);
        let mut normal = || (0..12).map(|_| random.next()).sum::<f64>();
        let points: Vec<[f64; 2]> = (0..4000)
            .map(|_| {
                let (u, v) = (normal(), normal());
                [3.0 + 2.0 * u, u + 0.3 * v]
            })
            .collect();
        let around = ellipse(&points, 0.9, 360).unwrap();
        let inside = |p: &[f64; 2]| {
            let mut odd = false;
            for (i, a) in around.iter().enumerate() {
                let b = around[(i + 1) % around.len()];
                if (a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
                {
                    odd = !odd;
                }
            }
            odd
        };
        let share = points.iter().filter(|p| inside(p)).count() as f64 / 4000.0;
        assert!((share - 0.9).abs() < 0.02, "{share}");
        assert!(ellipse(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]], 0.9, 60).is_none());
        assert!(ellipse(&points[..2], 0.9, 60).is_none());
        for _ in 0..200 {
            let [x, y, dx, dy] = [(); 4].map(|()| random.next());
            let t: Vec<f64> = random.vec(10);
            let line: Vec<[f64; 2]> = t.iter().map(|t| [x + t * dx, y + t * dy]).collect();
            assert!(ellipse(&line, 0.9, 60).is_none(), "{line:?}");
            let upright: Vec<[f64; 2]> = t.iter().map(|t| [x, *t]).collect();
            assert!(ellipse(&upright, 0.9, 60).is_none());
        }
    }

    #[test]
    fn ticks_are_round_and_inside() {
        assert_eq!(ticks(0.0, 10.0, 5), [0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        let small = ticks(-0.11, 0.09, 4);
        assert_eq!(small, [-0.1, -0.05, 0.0, 0.05]);
        assert!(small[2].is_sign_positive());
        let written: Vec<String> = ticks(0.0, 1.0, 10).iter().map(f64::to_string).collect();
        assert!(written.iter().all(|t| t.len() <= 3), "{written:?}");
        assert!(ticks(3.0, 3.0, 4).is_empty());
        assert!(ticks(f64::NAN, 3.0, 4).is_empty());
        assert!(ticks(0.21, 0.29, 1).is_empty());
    }
}
