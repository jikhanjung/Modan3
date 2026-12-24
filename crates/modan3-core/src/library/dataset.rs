//! Datasets and what they define for all their specimens.

use rusqlite::{Connection, OptionalExtension, Row};

use super::{
    CurveId, DatasetId, LandmarkId, Library, NOW, VariableId, expect_one, next_position, reorder,
};
use crate::curve::check_count;
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dataset {
    pub id: DatasetId,
    pub uuid: String,
    pub parent: Option<DatasetId>,
    pub name: String,
    pub description: String,
    /// 2 or 3. Fixed when the dataset is made.
    pub dimension: usize,
    pub created_at: String,
    pub modified_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandmarkDef {
    pub id: LandmarkId,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurveDef {
    pub id: CurveId,
    pub name: String,
    pub description: String,
    pub closed: bool,
    /// How many semi-landmarks every trace of this curve is resampled to.
    pub semi_landmarks: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub id: VariableId,
    pub name: String,
}

impl Library {
    /// Every dataset, siblings in their order. The tree follows from `parent`.
    pub fn datasets(&self) -> Result<Vec<Dataset>> {
        let sql = format!("{SELECT} ORDER BY position, id");
        let mut query = self.db.prepare_cached(&sql)?;
        let rows = query.query_map([], read_dataset)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn dataset(&self, id: DatasetId) -> Result<Dataset> {
        find(&self.db, id)
    }

    pub fn add_dataset(
        &mut self,
        parent: Option<DatasetId>,
        name: &str,
        dimension: usize,
    ) -> Result<DatasetId> {
        if !(2..=3).contains(&dimension) {
            return Err(Error::invalid("a dataset is either 2D or 3D"));
        }
        let name = required(name, "dataset")?;
        let tx = self.begin()?;
        if let Some(parent) = parent {
            find(&tx, parent)?;
        }
        tx.execute(
            "INSERT INTO dataset (parent_id, name, dimension, position)
             SELECT ?1, ?2, ?3, coalesce(max(position) + 1, 0) FROM dataset WHERE parent_id IS ?1",
            (parent, name, dimension as i64),
        )?;
        let id = DatasetId(tx.last_insert_rowid());
        tx.commit()?;
        Ok(id)
    }

    pub fn update_dataset(&mut self, id: DatasetId, name: &str, description: &str) -> Result<()> {
        let name = required(name, "dataset")?;
        let tx = self.begin()?;
        touch(&tx, id)?;
        tx.execute(
            "UPDATE dataset SET name = ?2, description = ?3 WHERE id = ?1",
            (id, name, description),
        )?;
        tx.commit()
    }

    /// Moves a dataset with everything below it to the end of `parent`.
    pub fn move_dataset(&mut self, id: DatasetId, parent: Option<DatasetId>) -> Result<()> {
        let tx = self.begin()?;
        find(&tx, id)?;
        if let Some(parent) = parent {
            find(&tx, parent)?;
            // UNION ends even if a damaged database has a loop of parents.
            let below_itself = tx
                .prepare(
                    "WITH RECURSIVE above(id) AS
                     (SELECT ?2 UNION SELECT d.parent_id FROM dataset d JOIN above ON d.id = above.id)
                     SELECT 1 FROM above WHERE id = ?1",
                )?
                .exists((id, parent))?;
            if below_itself {
                return Err(Error::invalid("a dataset cannot be moved into itself"));
            }
        }
        tx.execute(
            &format!(
                "UPDATE dataset SET parent_id = ?2, modified_at = {NOW}, position =
                 (SELECT coalesce(max(position) + 1, 0) FROM dataset WHERE parent_id IS ?2 AND id <> ?1)
                 WHERE id = ?1"
            ),
            (id, parent),
        )?;
        tx.commit()
    }

    /// The landmarks in their order.
    pub fn landmark_defs(&self, dataset: DatasetId) -> Result<Vec<LandmarkDef>> {
        landmark_defs(&self.db, dataset)
    }

    pub fn add_landmark_def(
        &mut self,
        dataset: DatasetId,
        name: &str,
        description: &str,
    ) -> Result<LandmarkId> {
        let tx = self.begin()?;
        touch(&tx, dataset)?;
        let position = next_position(&tx, "landmark_def", dataset)?;
        tx.execute(
            "INSERT INTO landmark_def (dataset_id, position, name, description) VALUES (?1, ?2, ?3, ?4)",
            (dataset, position, name.trim(), description),
        )?;
        let id = LandmarkId(tx.last_insert_rowid());
        tx.commit()?;
        Ok(id)
    }

    pub fn update_landmark_def(&mut self, def: &LandmarkDef) -> Result<()> {
        let tx = self.begin()?;
        touch(&tx, owner(&tx, "landmark_def", def.id.0, "landmark")?)?;
        tx.execute(
            "UPDATE landmark_def SET name = ?2, description = ?3 WHERE id = ?1",
            (def.id, def.name.trim(), &def.description),
        )?;
        tx.commit()
    }

    /// Removes a landmark **with its coordinates in every specimen**, its edges, the
    /// polygons that lose their area, and the baseline if it was part of it.
    pub fn remove_landmark_def(&mut self, id: LandmarkId) -> Result<()> {
        let tx = self.begin()?;
        let dataset = owner(&tx, "landmark_def", id.0, "landmark")?;
        touch(&tx, dataset)?;
        tx.execute(
            "UPDATE landmark_def SET baseline = NULL WHERE dataset_id = ?1
             AND EXISTS (SELECT 1 FROM landmark_def WHERE id = ?2 AND baseline IS NOT NULL)",
            (dataset, id),
        )?;
        tx.execute("DELETE FROM landmark_def WHERE id = ?1", [id])?;
        tx.execute(
            "DELETE FROM polygon WHERE dataset_id = ?1
             AND (SELECT count(*) FROM polygon_vertex WHERE polygon_id = polygon.id) < 3",
            [dataset],
        )?;
        tx.commit()
    }

    pub fn reorder_landmark_defs(&mut self, dataset: DatasetId, ids: &[LandmarkId]) -> Result<()> {
        let ids: Vec<i64> = ids.iter().map(|id| id.0).collect();
        self.reorder(dataset, "landmark_def", &ids)
    }

    /// The landmarks of the baseline, in its order. Empty if there is none.
    pub fn baseline(&self, dataset: DatasetId) -> Result<Vec<LandmarkId>> {
        let mut query = self.db.prepare_cached(
            "SELECT id FROM landmark_def WHERE dataset_id = ?1 AND baseline IS NOT NULL ORDER BY baseline",
        )?;
        let rows = query.query_map([dataset], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Up to three landmarks; none clears the baseline.
    pub fn set_baseline(&mut self, dataset: DatasetId, landmarks: &[LandmarkId]) -> Result<()> {
        let tx = self.begin()?;
        touch(&tx, dataset)?;
        set_baseline(&tx, dataset, landmarks)?;
        tx.commit()
    }

    /// The wireframe.
    pub fn edges(&self, dataset: DatasetId) -> Result<Vec<[LandmarkId; 2]>> {
        let mut query = self.db.prepare_cached(
            "SELECT from_id, to_id FROM edge WHERE dataset_id = ?1 ORDER BY 1, 2",
        )?;
        let rows = query.query_map([dataset], |r| Ok([r.get(0)?, r.get(1)?]))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Replaces the wireframe. The direction of an edge does not matter.
    pub fn set_edges(&mut self, dataset: DatasetId, edges: &[[LandmarkId; 2]]) -> Result<()> {
        let tx = self.begin()?;
        touch(&tx, dataset)?;
        tx.execute("DELETE FROM edge WHERE dataset_id = ?1", [dataset])?;
        insert_edges(&tx, dataset, edges)?;
        tx.commit()
    }

    pub fn polygons(&self, dataset: DatasetId) -> Result<Vec<Vec<LandmarkId>>> {
        let mut query = self.db.prepare_cached(
            "SELECT polygon_id, landmark_id FROM polygon_vertex WHERE dataset_id = ?1
             ORDER BY polygon_id, position",
        )?;
        let mut rows = query.query([dataset])?;
        let mut out: Vec<Vec<LandmarkId>> = Vec::new();
        let mut last = None;
        while let Some(row) = rows.next()? {
            let polygon: i64 = row.get(0)?;
            if last != Some(polygon) {
                out.push(Vec::new());
                last = Some(polygon);
            }
            if let Some(corners) = out.last_mut() {
                corners.push(row.get(1)?);
            }
        }
        Ok(out)
    }

    /// Replaces all polygons. Each needs at least three different landmarks.
    pub fn set_polygons(&mut self, dataset: DatasetId, polygons: &[Vec<LandmarkId>]) -> Result<()> {
        let tx = self.begin()?;
        touch(&tx, dataset)?;
        tx.execute("DELETE FROM polygon WHERE dataset_id = ?1", [dataset])?;
        insert_polygons(&tx, dataset, polygons)?;
        tx.commit()
    }

    /// The curves in their order.
    pub fn curve_defs(&self, dataset: DatasetId) -> Result<Vec<CurveDef>> {
        curve_defs(&self.db, dataset)
    }

    pub fn add_curve_def(
        &mut self,
        dataset: DatasetId,
        name: &str,
        closed: bool,
        semi_landmarks: usize,
    ) -> Result<CurveId> {
        check_count(semi_landmarks)?;
        let tx = self.begin()?;
        touch(&tx, dataset)?;
        let position = next_position(&tx, "curve_def", dataset)?;
        tx.execute(
            "INSERT INTO curve_def (dataset_id, position, name, closed, semi_landmarks) VALUES (?1, ?2, ?3, ?4, ?5)",
            (dataset, position, name.trim(), closed, semi_landmarks as i64),
        )?;
        let id = CurveId(tx.last_insert_rowid());
        tx.commit()?;
        Ok(id)
    }

    /// The traces stay as they are; only what is computed from them changes.
    pub fn update_curve_def(&mut self, def: &CurveDef) -> Result<()> {
        check_count(def.semi_landmarks)?;
        let tx = self.begin()?;
        touch(&tx, owner(&tx, "curve_def", def.id.0, "curve")?)?;
        tx.execute(
            "UPDATE curve_def SET name = ?2, description = ?3, closed = ?4, semi_landmarks = ?5 WHERE id = ?1",
            (
                def.id,
                def.name.trim(),
                &def.description,
                def.closed,
                def.semi_landmarks as i64,
            ),
        )?;
        tx.commit()
    }

    /// Removes a curve **with its trace in every specimen**.
    pub fn remove_curve_def(&mut self, id: CurveId) -> Result<()> {
        self.remove_def("curve_def", id.0, "curve")
    }

    pub fn reorder_curve_defs(&mut self, dataset: DatasetId, ids: &[CurveId]) -> Result<()> {
        let ids: Vec<i64> = ids.iter().map(|id| id.0).collect();
        self.reorder(dataset, "curve_def", &ids)
    }

    /// The variables in their order.
    pub fn variables(&self, dataset: DatasetId) -> Result<Vec<Variable>> {
        let mut query = self.db.prepare_cached(
            "SELECT id, name FROM variable WHERE dataset_id = ?1 ORDER BY position, id",
        )?;
        let rows = query.query_map([dataset], |r| {
            Ok(Variable {
                id: r.get(0)?,
                name: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_variable(&mut self, dataset: DatasetId, name: &str) -> Result<VariableId> {
        let name = required(name, "variable")?;
        let tx = self.begin()?;
        touch(&tx, dataset)?;
        check_new_variable(&tx, dataset, None, name)?;
        let position = next_position(&tx, "variable", dataset)?;
        tx.execute(
            "INSERT INTO variable (dataset_id, position, name) VALUES (?1, ?2, ?3)",
            (dataset, position, name),
        )?;
        let id = VariableId(tx.last_insert_rowid());
        tx.commit()?;
        Ok(id)
    }

    pub fn rename_variable(&mut self, id: VariableId, name: &str) -> Result<()> {
        let name = required(name, "variable")?;
        let tx = self.begin()?;
        let dataset = owner(&tx, "variable", id.0, "variable")?;
        touch(&tx, dataset)?;
        check_new_variable(&tx, dataset, Some(id), name)?;
        tx.execute("UPDATE variable SET name = ?2 WHERE id = ?1", (id, name))?;
        tx.commit()
    }

    /// Removes a variable **with its value in every specimen**.
    pub fn remove_variable(&mut self, id: VariableId) -> Result<()> {
        self.remove_def("variable", id.0, "variable")
    }

    pub fn reorder_variables(&mut self, dataset: DatasetId, ids: &[VariableId]) -> Result<()> {
        let ids: Vec<i64> = ids.iter().map(|id| id.0).collect();
        self.reorder(dataset, "variable", &ids)
    }

    fn remove_def(&mut self, table: &str, id: i64, what: &str) -> Result<()> {
        let tx = self.begin()?;
        touch(&tx, owner(&tx, table, id, what)?)?;
        tx.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
        tx.commit()
    }

    pub(super) fn reorder(&mut self, dataset: DatasetId, table: &str, ids: &[i64]) -> Result<()> {
        let tx = self.begin()?;
        touch(&tx, dataset)?;
        reorder(&tx, table, dataset, ids)?;
        tx.commit()
    }
}

const SELECT: &str = "SELECT id, uuid, parent_id, name, description, dimension, created_at, modified_at FROM dataset";

fn read_dataset(r: &Row<'_>) -> rusqlite::Result<Dataset> {
    Ok(Dataset {
        id: r.get(0)?,
        uuid: r.get(1)?,
        parent: r.get(2)?,
        name: r.get(3)?,
        description: r.get(4)?,
        dimension: if r.get::<_, i64>(5)? == 3 { 3 } else { 2 },
        created_at: r.get(6)?,
        modified_at: r.get(7)?,
    })
}

pub(super) fn find(db: &Connection, id: DatasetId) -> Result<Dataset> {
    db.prepare_cached(&format!("{SELECT} WHERE id = ?1"))?
        .query_row([id], read_dataset)
        .optional()?
        .ok_or_else(|| Error::invalid("the dataset no longer exists"))
}

pub(super) fn landmark_defs(db: &Connection, dataset: DatasetId) -> Result<Vec<LandmarkDef>> {
    let mut query = db.prepare_cached(
        "SELECT id, name, description FROM landmark_def WHERE dataset_id = ?1 ORDER BY position, id",
    )?;
    let rows = query.query_map([dataset], |r| {
        Ok(LandmarkDef {
            id: r.get(0)?,
            name: r.get(1)?,
            description: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(super) fn curve_defs(db: &Connection, dataset: DatasetId) -> Result<Vec<CurveDef>> {
    let mut query = db.prepare_cached(
        "SELECT id, name, description, closed, semi_landmarks FROM curve_def
         WHERE dataset_id = ?1 ORDER BY position, id",
    )?;
    let rows = query.query_map([dataset], |r| {
        Ok(CurveDef {
            id: r.get(0)?,
            name: r.get(1)?,
            description: r.get(2)?,
            closed: r.get(3)?,
            semi_landmarks: usize::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(super) fn set_baseline(
    db: &Connection,
    dataset: DatasetId,
    landmarks: &[LandmarkId],
) -> Result<()> {
    if landmarks.len() > 3 || has_duplicates(landmarks) {
        return Err(Error::invalid(
            "a baseline consists of up to three different landmarks",
        ));
    }
    db.execute(
        "UPDATE landmark_def SET baseline = NULL WHERE dataset_id = ?1",
        [dataset],
    )?;
    for (i, id) in landmarks.iter().enumerate() {
        let changed = db.execute(
            "UPDATE landmark_def SET baseline = ?3 WHERE id = ?1 AND dataset_id = ?2",
            (id, dataset, i as i64 + 1),
        )?;
        expect_one(changed, "landmark")?;
    }
    Ok(())
}

pub(super) fn insert_edges(
    db: &Connection,
    dataset: DatasetId,
    edges: &[[LandmarkId; 2]],
) -> Result<()> {
    let mut insert = db.prepare_cached(
        "INSERT INTO edge (dataset_id, from_id, to_id) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
    )?;
    for [a, b] in edges {
        if a == b {
            return Err(Error::invalid("an edge joins two different landmarks"));
        }
        insert.execute((dataset, a.min(b), a.max(b)))?;
    }
    Ok(())
}

pub(super) fn insert_polygons(
    db: &Connection,
    dataset: DatasetId,
    polygons: &[Vec<LandmarkId>],
) -> Result<()> {
    let mut insert = db.prepare_cached(
        "INSERT INTO polygon_vertex (polygon_id, dataset_id, position, landmark_id) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for corners in polygons {
        if corners.len() < 3 || has_duplicates(corners) {
            return Err(Error::invalid(
                "a polygon needs at least three different landmarks",
            ));
        }
        db.execute("INSERT INTO polygon (dataset_id) VALUES (?1)", [dataset])?;
        let polygon = db.last_insert_rowid();
        for (i, id) in corners.iter().enumerate() {
            insert.execute((polygon, dataset, i as i64, id))?;
        }
    }
    Ok(())
}

/// Marks a dataset as changed; an error if it no longer exists.
pub(super) fn touch(db: &Connection, id: DatasetId) -> Result<()> {
    let sql = format!("UPDATE dataset SET modified_at = {NOW} WHERE id = ?1");
    expect_one(db.prepare_cached(&sql)?.execute([id])?, "dataset")
}

/// The dataset of a row in one of the tables that belong to a dataset.
pub(super) fn owner(db: &Connection, table: &str, id: i64, what: &str) -> Result<DatasetId> {
    db.prepare_cached(&format!("SELECT dataset_id FROM {table} WHERE id = ?1"))?
        .query_row([id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::invalid(format!("the {what} no longer exists")))
}

pub(super) fn required<'a>(name: &'a str, what: &str) -> Result<&'a str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::invalid(format!("the {what} needs a name")));
    }
    Ok(name)
}

fn check_new_variable(
    db: &Connection,
    dataset: DatasetId,
    except: Option<VariableId>,
    name: &str,
) -> Result<()> {
    let taken = db
        .prepare_cached(
            "SELECT 1 FROM variable WHERE dataset_id = ?1 AND name = ?2 AND id IS NOT ?3",
        )?
        .exists((dataset, name, except))?;
    if taken {
        return Err(Error::invalid(format!(
            "there is already a variable named '{name}'"
        )));
    }
    Ok(())
}

pub(super) fn has_duplicates(ids: &[LandmarkId]) -> bool {
    ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id))
}
