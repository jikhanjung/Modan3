//! Specimens and what is recorded for each: landmarks, curve traces, variable values.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row};
use serde_json::{Value, json};

use super::dataset::{find, landmark_defs, owner, required, touch};
use super::{
    CurveId, DatasetId, LandmarkId, Library, NOW, SpecimenId, VariableId, expect_one, next_position,
};
use crate::error::{Error, Result};
use crate::shape::Points;

#[derive(Debug, Clone, PartialEq)]
pub struct Specimen {
    pub id: SpecimenId,
    pub uuid: String,
    pub dataset: DatasetId,
    pub name: String,
    pub description: String,
    pub pixels_per_mm: Option<f64>,
    pub created_at: String,
    pub modified_at: String,
}

/// A landmark that is recorded. One without a record has not been placed yet.
#[derive(Debug, Clone, PartialEq)]
pub enum LandmarkValue {
    /// As many coordinates as the dataset has dimensions.
    At(Vec<f64>),
    /// It cannot be placed, for example because that part is broken off. Again one entry
    /// per dimension: Modan2 lets one coordinate be known when the others are not.
    Missing(Vec<Option<f64>>),
}

/// What a list of specimens shows about each.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overview {
    pub placed: usize,
    pub missing: usize,
    /// In the units of the landmarks. `None` unless every landmark is placed.
    pub centroid_size: Option<f64>,
    /// How many curves are traced.
    pub traced: usize,
    pub has_image: bool,
    pub has_model: bool,
}

/// A curve as it was drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Trace {
    pub points: Points,
    /// The clicks between which an edge-following trace was computed.
    pub anchors: Option<Points>,
}

impl Library {
    /// The specimens of a dataset in their order.
    pub fn specimens(&self, dataset: DatasetId) -> Result<Vec<Specimen>> {
        let sql = format!("{SELECT} WHERE dataset_id = ?1 ORDER BY position, id");
        let mut query = self.db.prepare_cached(&sql)?;
        let rows = query.query_map([dataset], read_specimen)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn specimen(&self, id: SpecimenId) -> Result<Specimen> {
        self.db
            .prepare_cached(&format!("{SELECT} WHERE id = ?1"))?
            .query_row([id], read_specimen)
            .optional()?
            .ok_or_else(|| Error::invalid("the specimen no longer exists"))
    }

    pub fn add_specimen(&mut self, dataset: DatasetId, name: &str) -> Result<SpecimenId> {
        let name = required(name, "specimen")?;
        let tx = self.begin()?;
        touch(&tx, dataset)?;
        let position = next_position(&tx, "specimen", dataset)?;
        tx.execute(
            "INSERT INTO specimen (dataset_id, position, name) VALUES (?1, ?2, ?3)",
            (dataset, position, name),
        )?;
        let id = SpecimenId(tx.last_insert_rowid());
        tx.commit()?;
        Ok(id)
    }

    pub fn update_specimen(
        &mut self,
        id: SpecimenId,
        name: &str,
        description: &str,
        pixels_per_mm: Option<f64>,
    ) -> Result<()> {
        if pixels_per_mm.is_some_and(|s| !s.is_finite() || s <= 0.0) {
            return Err(Error::invalid("the scale must be greater than 0"));
        }
        let name = required(name, "specimen")?;
        let tx = self.begin()?;
        touch_specimen(&tx, id)?;
        tx.execute(
            "UPDATE specimen SET name = ?2, description = ?3, pixels_per_mm = ?4 WHERE id = ?1",
            (id, name, description, pixels_per_mm),
        )?;
        tx.commit()
    }

    pub fn reorder_specimens(&mut self, dataset: DatasetId, ids: &[SpecimenId]) -> Result<()> {
        let ids: Vec<i64> = ids.iter().map(|id| id.0).collect();
        self.reorder(dataset, "specimen", &ids)
    }

    /// What to show in a list of the specimens of a dataset.
    pub fn overview(&self, dataset: DatasetId) -> Result<HashMap<SpecimenId, Overview>> {
        let dimension = find(&self.db, dataset)?.dimension;
        let landmarks = landmark_defs(&self.db, dataset)?.len();
        let mut out: HashMap<SpecimenId, Overview> = HashMap::new();

        let mut placed: HashMap<SpecimenId, Vec<f64>> = HashMap::new();
        let mut query = self.db.prepare_cached(
            "SELECT s.id, l.missing, l.x, l.y, l.z FROM specimen s LEFT JOIN landmark l ON l.specimen_id = s.id
             WHERE s.dataset_id = ?1",
        )?;
        let mut rows = query.query([dataset])?;
        while let Some(r) = rows.next()? {
            let id = r.get(0)?;
            let overview = out.entry(id).or_default();
            match r.get(1)? {
                None => {}
                Some(true) => overview.missing += 1,
                Some(false) => {
                    overview.placed += 1;
                    let coords = placed.entry(id).or_default();
                    for i in 2..2 + dimension {
                        coords.push(r.get(i)?);
                    }
                }
            }
        }
        for (id, coords) in placed {
            if let Some(overview) = out.get_mut(&id).filter(|o| o.placed == landmarks) {
                overview.centroid_size = Some(Points::new(dimension, coords)?.centroid_size());
            }
        }

        // By the index of the curves: the rows themselves hold the long traces.
        let mut query = self.db.prepare_cached(
            "SELECT t.specimen_id, count(*) FROM curve_def c JOIN curve_trace t ON t.curve_id = c.id
             WHERE c.dataset_id = ?1 GROUP BY t.specimen_id",
        )?;
        let mut rows = query.query([dataset])?;
        while let Some(r) = rows.next()? {
            if let Some(overview) = out.get_mut(&r.get(0)?) {
                overview.traced = usize::try_from(r.get::<_, i64>(1)?).unwrap_or(0);
            }
        }

        let mut query = self.db.prepare_cached(
            "SELECT s.id, a.kind FROM specimen s JOIN attachment a ON a.specimen_id = s.id WHERE s.dataset_id = ?1",
        )?;
        let mut rows = query.query([dataset])?;
        while let Some(r) = rows.next()? {
            if let Some(overview) = out.get_mut(&r.get(0)?) {
                match r.get_ref(1)?.as_str() {
                    Ok("image") => overview.has_image = true,
                    Ok("model") => overview.has_model = true,
                    _ => {}
                }
            }
        }
        Ok(out)
    }

    /// The recorded landmarks in the order of the dataset.
    pub fn landmarks(&self, specimen: SpecimenId) -> Result<Vec<(LandmarkId, LandmarkValue)>> {
        let mut query = self.db.prepare_cached(
            "SELECT l.landmark_id, l.missing, d.dimension, l.x, l.y, l.z
             FROM landmark l JOIN landmark_def n ON n.id = l.landmark_id JOIN dataset d ON d.id = l.dataset_id
             WHERE l.specimen_id = ?1 ORDER BY n.position, n.id",
        )?;
        let mut rows = query.query([specimen])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let dimension = if r.get::<_, i64>(2)? == 3 { 3 } else { 2 };
            let columns = 3..3 + dimension;
            let value = if r.get(1)? {
                let known = columns.map(|i| r.get(i)).collect::<rusqlite::Result<_>>()?;
                LandmarkValue::Missing(known)
            } else {
                let at = columns.map(|i| r.get(i)).collect::<rusqlite::Result<_>>()?;
                LandmarkValue::At(at)
            };
            out.push((r.get(0)?, value));
        }
        Ok(out)
    }

    /// Records landmarks; `None` makes one "not placed yet" again. Landmarks that are
    /// not in the list stay as they are.
    pub fn set_landmarks(
        &mut self,
        specimen: SpecimenId,
        values: &[(LandmarkId, Option<LandmarkValue>)],
    ) -> Result<()> {
        let tx = self.begin()?;
        let dataset = touch_specimen(&tx, specimen)?;
        let dimension = find(&tx, dataset)?.dimension;
        for (landmark, value) in values {
            let (missing, at) = match value {
                None => {
                    tx.prepare_cached(
                        "DELETE FROM landmark WHERE specimen_id = ?1 AND landmark_id = ?2",
                    )?
                    .execute((specimen, landmark))?;
                    continue;
                }
                Some(LandmarkValue::At(at)) => (false, at.iter().copied().map(Some).collect()),
                Some(LandmarkValue::Missing(known)) => (true, known.clone()),
            };
            if at.len() != dimension || at.iter().flatten().any(|v| !v.is_finite()) {
                return Err(Error::invalid(format!(
                    "a landmark of this dataset has {dimension} coordinates"
                )));
            }
            if owner(&tx, "landmark_def", landmark.0, "landmark")? != dataset {
                return Err(Error::invalid("the landmark belongs to another dataset"));
            }
            let coordinate = |i: usize| at.get(i).copied().flatten();
            insert_landmark(
                &tx,
                (specimen, dataset, *landmark),
                missing,
                [coordinate(0), coordinate(1), coordinate(2)],
            )?;
        }
        tx.commit()
    }

    /// The traced curves in the order of the dataset.
    pub fn traces(&self, specimen: SpecimenId) -> Result<Vec<(CurveId, Trace)>> {
        let mut query = self.db.prepare_cached(
            "SELECT t.curve_id, t.points, t.anchors, d.dimension
             FROM curve_trace t JOIN curve_def c ON c.id = t.curve_id JOIN dataset d ON d.id = t.dataset_id
             WHERE t.specimen_id = ?1 ORDER BY c.position, c.id",
        )?;
        let mut rows = query.query([specimen])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let dimension = r.get::<_, i64>(3)? as usize;
            let points = points_from_json(&r.get::<_, String>(1)?, dimension)?;
            let anchors = r
                .get::<_, Option<String>>(2)?
                .map(|text| points_from_json(&text, dimension))
                .transpose()?;
            out.push((r.get(0)?, Trace { points, anchors }));
        }
        Ok(out)
    }

    /// Records the trace of a curve; `None` removes it.
    pub fn set_trace(
        &mut self,
        specimen: SpecimenId,
        curve: CurveId,
        trace: Option<&Trace>,
    ) -> Result<()> {
        let tx = self.begin()?;
        let dataset = touch_specimen(&tx, specimen)?;
        if let Some(trace) = trace {
            let dimension = find(&tx, dataset)?.dimension;
            let anchors = trace.anchors.as_ref();
            if trace.points.dim() != dimension || anchors.is_some_and(|a| a.dim() != dimension) {
                return Err(Error::invalid(format!(
                    "a curve of this dataset has {dimension} coordinates per point"
                )));
            }
            if trace.points.len() < 2 {
                return Err(Error::invalid("a curve needs at least 2 traced points"));
            }
            if owner(&tx, "curve_def", curve.0, "curve")? != dataset {
                return Err(Error::invalid("the curve belongs to another dataset"));
            }
            insert_trace(&tx, (specimen, dataset, curve), &trace.points, anchors)?;
        } else {
            tx.execute(
                "DELETE FROM curve_trace WHERE specimen_id = ?1 AND curve_id = ?2",
                (specimen, curve),
            )?;
        }
        tx.commit()
    }

    /// Every value recorded in a dataset.
    pub fn values(&self, dataset: DatasetId) -> Result<Vec<(SpecimenId, VariableId, String)>> {
        let mut query = self.db.prepare_cached(
            "SELECT v.specimen_id, v.variable_id, v.value FROM specimen s
             JOIN variable_value v ON v.specimen_id = s.id JOIN variable n ON n.id = v.variable_id
             WHERE s.dataset_id = ?1 ORDER BY s.position, s.id, n.position, n.id",
        )?;
        let rows = query.query_map([dataset], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records the value of a variable. An empty one is the same as none.
    pub fn set_value(
        &mut self,
        specimen: SpecimenId,
        variable: VariableId,
        value: &str,
    ) -> Result<()> {
        let value = value.trim();
        let tx = self.begin()?;
        let dataset = touch_specimen(&tx, specimen)?;
        if value.is_empty() {
            tx.execute(
                "DELETE FROM variable_value WHERE specimen_id = ?1 AND variable_id = ?2",
                (specimen, variable),
            )?;
        } else {
            if owner(&tx, "variable", variable.0, "variable")? != dataset {
                return Err(Error::invalid("the variable belongs to another dataset"));
            }
            insert_value(&tx, (specimen, dataset, variable), value)?;
        }
        tx.commit()
    }
}

const SELECT: &str = "SELECT id, uuid, dataset_id, name, description, pixels_per_mm, created_at, modified_at FROM specimen";

fn read_specimen(r: &Row<'_>) -> rusqlite::Result<Specimen> {
    Ok(Specimen {
        id: r.get(0)?,
        uuid: r.get(1)?,
        dataset: r.get(2)?,
        name: r.get(3)?,
        description: r.get(4)?,
        pixels_per_mm: r.get(5)?,
        created_at: r.get(6)?,
        modified_at: r.get(7)?,
    })
}

/// Marks a specimen as changed and returns its dataset.
pub(super) fn touch_specimen(db: &Connection, id: SpecimenId) -> Result<DatasetId> {
    let sql = format!("UPDATE specimen SET modified_at = {NOW} WHERE id = ?1");
    expect_one(db.prepare_cached(&sql)?.execute([id])?, "specimen")?;
    owner(db, "specimen", id.0, "specimen")
}

/// `at` may hold the known coordinates of a missing landmark.
pub(super) fn insert_landmark(
    db: &Connection,
    (specimen, dataset, landmark): (SpecimenId, DatasetId, LandmarkId),
    missing: bool,
    at: [Option<f64>; 3],
) -> Result<()> {
    db.prepare_cached(
        "INSERT OR REPLACE INTO landmark (specimen_id, dataset_id, landmark_id, missing, x, y, z)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?
    .execute((specimen, dataset, landmark, missing, at[0], at[1], at[2]))?;
    Ok(())
}

pub(super) fn insert_trace(
    db: &Connection,
    (specimen, dataset, curve): (SpecimenId, DatasetId, CurveId),
    points: &Points,
    anchors: Option<&Points>,
) -> Result<()> {
    db.prepare_cached(
        "INSERT OR REPLACE INTO curve_trace (specimen_id, dataset_id, curve_id, points, anchors)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?
    .execute((
        specimen,
        dataset,
        curve,
        points_to_json(points),
        anchors.map(points_to_json),
    ))?;
    Ok(())
}

pub(super) fn insert_value(
    db: &Connection,
    (specimen, dataset, variable): (SpecimenId, DatasetId, VariableId),
    value: &str,
) -> Result<()> {
    db.prepare_cached(
        "INSERT OR REPLACE INTO variable_value (specimen_id, dataset_id, variable_id, value)
         VALUES (?1, ?2, ?3, ?4)",
    )?
    .execute((specimen, dataset, variable, value))?;
    Ok(())
}

fn points_to_json(points: &Points) -> String {
    json!(points.iter().collect::<Vec<_>>()).to_string()
}

fn points_from_json(text: &str, dimension: usize) -> Result<Points> {
    serde_json::from_str(text)
        .ok()
        .and_then(|value| points_from_value(&value, dimension))
        .ok_or_else(|| Error::Database("a stored curve is damaged".into()))
}

/// Points written as `[[x, y], ...]`; `None` if they are anything else.
pub(super) fn points_from_value(value: &Value, dimension: usize) -> Option<Points> {
    let mut coords = Vec::new();
    for point in value.as_array()? {
        let point = point.as_array()?;
        if point.len() != dimension {
            return None;
        }
        for v in point {
            coords.push(v.as_f64()?);
        }
    }
    Points::new(dimension, coords).ok()
}
