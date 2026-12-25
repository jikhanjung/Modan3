//! Where the eye is when a specimen in space is looked at in perspective.

/// How many times the longest side of a specimen lies between its middle and the eye. Modan2
/// scales the wider of width and height to 2.5 and looks at it from a distance of 5.
const SIDES_AWAY: f64 = 2.0;

/// The distance of the eye from the middle of a specimen, in radii of the ball around it. Given
/// are the sides of the box around the specimen and the radius of that ball.
///
/// It is that of Modan2 unless a specimen is deeper than it is wide and high: Modan2 does not
/// look at the depth, so its eye comes very near to such a specimen, or into it. Here it stays
/// outside. The radius is at most half the diagonal of the box, so that there are always 2.3
/// radii or more.
#[must_use]
pub fn eye_distance(sides: [f64; 3], radius: f64) -> f64 {
    let longest = sides.into_iter().fold(0.0, f64::max);
    let distance = SIDES_AWAY * longest / radius;
    // One landmark alone, or nothing at all, has no size: any distance will do.
    if distance.is_finite() && distance > 0.0 {
        distance.clamp(2.0, 4.0)
    } else {
        4.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_is_twice_the_longest_side_away() {
        // A ball of the radius 3, a cube of the side 2, and a flat square plate.
        assert_eq!(eye_distance([6.0; 3], 3.0), 4.0);
        assert!((eye_distance([2.0; 3], 3.0_f64.sqrt()) - 4.0 / 3.0_f64.sqrt()).abs() < 1e-12);
        assert!((eye_distance([2.0, 2.0, 0.0], 2.0_f64.sqrt()) - 8.0_f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn it_does_not_matter_which_side_is_the_longest() {
        let radius = (1.0_f64 + 4.0 + 25.0).sqrt() / 2.0;
        let along = [[1.0, 2.0, 5.0], [5.0, 1.0, 2.0], [2.0, 5.0, 1.0]];
        for sides in along {
            assert!((eye_distance(sides, radius) - 10.0 / radius).abs() < 1e-12);
        }
    }

    #[test]
    fn the_eye_is_always_outside_the_ball() {
        for sides in [
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [f64::NAN; 3],
            [1e300; 3],
            [1.0; 3],
        ] {
            let radius = sides.iter().map(|s| s * s).sum::<f64>().sqrt() / 2.0;
            let distance = eye_distance(sides, radius);
            assert!((2.0..=4.0).contains(&distance), "{sides:?}: {distance}");
        }
    }
}
