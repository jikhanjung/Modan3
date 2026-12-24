//! Helpers for unit tests.

/// Repeatable pseudo-random numbers (xorshift64*), so that a failure can be repeated.
pub struct Random(pub u64);

impl Random {
    /// Uniform in [-1, 1).
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        bits as f64 / (1_u64 << 52) as f64 - 1.0
    }

    pub fn vec(&mut self, n: usize) -> Vec<f64> {
        (0..n).map(|_| self.next()).collect()
    }

    /// A uniformly random proper rotation of row vectors.
    pub fn rotation(&mut self) -> [[f64; 3]; 3] {
        let q = loop {
            let q = [self.next(), self.next(), self.next(), self.next()];
            let l = q.iter().map(|v| v * v).sum::<f64>().sqrt();
            if (0.01..=1.0).contains(&l) {
                break q.map(|v| v / l);
            }
        };
        let [w, x, y, z] = q;
        [
            [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y + w * z),
                2.0 * (x * z - w * y),
            ],
            [
                2.0 * (x * y - w * z),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z + w * x),
            ],
            [
                2.0 * (x * z + w * y),
                2.0 * (y * z - w * x),
                1.0 - 2.0 * (x * x + y * y),
            ],
        ]
    }
}

pub fn turn(coords: &[f64], r: &[[f64; 3]; 3]) -> Vec<f64> {
    coords
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [0, 1, 2].map(|k| (0..3).map(|i| p[i] * r[i][k]).sum()))
        .collect()
}
