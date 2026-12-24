//! Point configurations and the flat vectors every analysis consumes.

use crate::error::{Error, Result};

/// Points of one dimension (2 or 3), stored flat: `x0 y0 x1 y1 ...`. Always finite.
#[derive(Debug, Clone, PartialEq)]
pub struct Points {
    dim: usize,
    coords: Vec<f64>,
}

impl Points {
    pub fn new(dim: usize, coords: Vec<f64>) -> Result<Self> {
        if !(2..=3).contains(&dim) {
            return Err(Error::invalid(format!("dimension {dim} is not 2 or 3")));
        }
        if !coords.len().is_multiple_of(dim) {
            return Err(Error::invalid(
                "coordinate count does not fit the dimension",
            ));
        }
        if coords.iter().any(|c| !c.is_finite()) {
            return Err(Error::invalid("coordinates must be finite numbers"));
        }
        Ok(Self { dim, coords })
    }

    pub fn dim(&self) -> usize {
        self.dim
    }

    pub fn len(&self) -> usize {
        self.coords.len() / self.dim
    }

    pub fn is_empty(&self) -> bool {
        self.coords.is_empty()
    }

    pub fn coords(&self) -> &[f64] {
        &self.coords
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &[f64]> {
        self.coords.chunks_exact(self.dim)
    }

    /// Appends the points of `other`, which must have the same dimension.
    pub fn extend(&mut self, other: &Points) -> Result<()> {
        if self.dim != other.dim {
            return Err(Error::invalid("cannot join 2D and 3D points"));
        }
        self.coords.extend_from_slice(&other.coords);
        Ok(())
    }

    pub fn centroid(&self) -> Vec<f64> {
        let n = self.len().max(1) as f64;
        let mut c = vec![0.0; self.dim];
        for p in self.iter() {
            for (sum, v) in c.iter_mut().zip(p) {
                *sum += v / n;
            }
        }
        c
    }

    /// Square root of the summed squared distances to the centroid.
    pub fn centroid_size(&self) -> f64 {
        let c = self.centroid();
        self.iter()
            .flat_map(|p| p.iter().zip(&c).map(|(v, m)| (v - m).powi(2)))
            .sum::<f64>()
            .sqrt()
    }

    /// Centred on the origin and scaled to centroid size 1.
    pub(crate) fn centred_unit(&self) -> Result<Self> {
        let size = self.centroid_size();
        // The centroid carries rounding errors, so equal points rarely give exactly 0.
        let largest = self.coords.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        let noise = 1e-12 * largest * (self.coords.len() as f64).sqrt();
        if !size.is_finite() || size <= noise {
            return Err(Error::invalid("all points coincide, so there is no shape"));
        }
        let c = self.centroid();
        let coords = self
            .iter()
            .flat_map(|p| p.iter().zip(&c).map(|(v, m)| (v - m) / size))
            .collect();
        Self::new(self.dim, coords)
    }
}

/// One row per specimen, all of the same length. Landmarks, semi-landmarks and
/// outlines all end up here, so the statistics never need to know which it was.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeMatrix {
    columns: usize,
    data: Vec<f64>,
}

impl ShapeMatrix {
    pub fn from_rows<'a>(rows: impl IntoIterator<Item = &'a [f64]>) -> Result<Self> {
        let mut columns = 0;
        let mut data = Vec::new();
        for (i, row) in rows.into_iter().enumerate() {
            if i == 0 {
                columns = row.len();
            }
            if row.len() != columns {
                return Err(Error::invalid(format!(
                    "specimen {} has {} values but the first has {columns}",
                    i + 1,
                    row.len()
                )));
            }
            data.extend_from_slice(row);
        }
        if columns == 0 {
            return Err(Error::invalid("there is no shape data"));
        }
        if data.iter().any(|v| !v.is_finite()) {
            return Err(Error::invalid("shape data must be finite numbers"));
        }
        Ok(Self { columns, data })
    }

    pub fn rows(&self) -> usize {
        self.data.len() / self.columns
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn data(&self) -> &[f64] {
        &self.data
    }

    pub fn row(&self, i: usize) -> Option<&[f64]> {
        self.data.chunks_exact(self.columns).nth(i)
    }
}
