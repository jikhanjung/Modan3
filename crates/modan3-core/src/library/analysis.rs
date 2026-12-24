//! From the specimens of a dataset to an analysis, and the analyses that were kept.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, Row};
use serde_json::Value;

use super::dataset::{curve_defs, find, landmark_defs, required};
use super::{AnalysisId, CurveDef, CurveId, DatasetId, Library, SpecimenId, expect_one};
use crate::curve::{CurveSpec, with_semilandmarks};
use crate::error::{Error, Result};
use crate::shape::Points;

/// What an analysis is run on. The same specimens can be analysed in each way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Landmarks,
    /// The landmarks followed by the semi-landmarks of every curve.
    LandmarksAndCurves,
    /// The trace of one closed curve, for elliptic Fourier analysis.
    Outline(CurveId),
}

impl Source {
    fn key(self) -> &'static str {
        match self {
            Self::Landmarks => "landmarks",
            Self::LandmarksAndCurves => "landmarks_and_curves",
            Self::Outline(_) => "outline",
        }
    }
}

pub struct NewAnalysis<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub source: Source,
    pub parameters: &'a Value,
    /// Everything the results were computed from. Name the specimens by their uuid: an id
    /// means nothing in another library.
    pub input: &'a Value,
    pub results: &'a Value,
}

/// The [`Source`] of an analysis that was kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredSource {
    Landmarks,
    LandmarksAndCurves,
    /// The name is that of the time of the analysis; the curve may no longer exist.
    Outline {
        curve: CurveId,
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisSummary {
    pub id: AnalysisId,
    pub name: String,
    pub description: String,
    pub source: StoredSource,
    pub app_version: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub summary: AnalysisSummary,
    pub parameters: Value,
    pub input: Value,
    pub results: Value,
    /// How the user arranged the charts.
    pub view: Option<Value>,
}

impl Library {
    /// The points of every specimen in order, ready for an analysis. An error that names
    /// the specimens if any of them is incomplete.
    pub fn configurations(
        &self,
        dataset: DatasetId,
        source: Source,
    ) -> Result<Vec<(SpecimenId, Points)>> {
        let dimension = find(&self.db, dataset)?.dimension;
        let curves = curve_defs(&self.db, dataset)?;
        if let Source::Outline(id) = source {
            closed_curve(&curves, id)?;
        }
        let (mut fixed, per_specimen) = match source {
            Source::Outline(_) => (HashMap::new(), 0),
            _ => (
                self.placed(dataset, dimension)?,
                landmark_defs(&self.db, dataset)?.len(),
            ),
        };
        let mut out = Vec::new();
        let mut incomplete = Vec::new();
        for specimen in self.specimens(dataset)? {
            let coords = fixed.remove(&specimen.id).unwrap_or_default();
            if coords.len() != per_specimen * dimension {
                incomplete.push(specimen.name);
                continue;
            }
            let mut points = Points::new(dimension, coords)?;
            if source != Source::Landmarks {
                let traces: HashMap<_, _> = self.traces(specimen.id)?.into_iter().collect();
                if let Source::Outline(id) = source {
                    let Some(trace) = traces.get(&id) else {
                        incomplete.push(specimen.name);
                        continue;
                    };
                    points = trace.points.clone();
                } else {
                    let specs: Vec<_> = curves
                        .iter()
                        .filter_map(|c| {
                            traces.get(&c.id).map(|t| CurveSpec {
                                trace: &t.points,
                                count: c.semi_landmarks,
                                closed: c.closed,
                            })
                        })
                        .collect();
                    if specs.len() != curves.len() {
                        incomplete.push(specimen.name);
                        continue;
                    }
                    points = with_semilandmarks(&points, &specs)
                        .map_err(|e| Error::invalid(format!("{}: {e}", specimen.name)))?;
                }
            }
            out.push((specimen.id, points));
        }
        if incomplete.is_empty() {
            return Ok(out);
        }
        let more = incomplete.len().saturating_sub(5);
        incomplete.truncate(5);
        let mut message = format!(
            "landmarks or curves are missing in {}",
            incomplete.join(", ")
        );
        if more > 0 {
            message.push_str(&format!(" and {more} more"));
        }
        Err(Error::invalid(message))
    }

    /// The coordinates of the landmarks that are placed, in order, for every specimen.
    fn placed(
        &self,
        dataset: DatasetId,
        dimension: usize,
    ) -> Result<HashMap<SpecimenId, Vec<f64>>> {
        let mut query = self.db.prepare_cached(
            "SELECT l.specimen_id, l.x, l.y, l.z FROM specimen s
             JOIN landmark l ON l.specimen_id = s.id JOIN landmark_def n ON n.id = l.landmark_id
             WHERE s.dataset_id = ?1 AND l.missing = 0 ORDER BY s.position, s.id, n.position, n.id",
        )?;
        let mut rows = query.query([dataset])?;
        let mut out: HashMap<_, Vec<f64>> = HashMap::new();
        while let Some(r) = rows.next()? {
            let coords = out.entry(r.get(0)?).or_default();
            for i in 1..=dimension {
                coords.push(r.get(i)?);
            }
        }
        Ok(out)
    }

    /// The analyses of a dataset, newest first.
    pub fn analyses(&self, dataset: DatasetId) -> Result<Vec<AnalysisSummary>> {
        let sql = format!(
            "SELECT {SUMMARY} FROM analysis WHERE dataset_id = ?1 ORDER BY created_at DESC, id DESC"
        );
        let mut query = self.db.prepare_cached(&sql)?;
        let rows = query.query_map([dataset], read_summary)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn analysis(&self, id: AnalysisId) -> Result<Analysis> {
        let sql = format!(
            "SELECT {SUMMARY}, parameters, input, results, view
             FROM analysis JOIN analysis_data ON analysis_id = id WHERE id = ?1"
        );
        let (summary, [parameters, input, results], view) = self
            .db
            .query_row(&sql, [id], |r| {
                Ok((
                    read_summary(r)?,
                    [r.get::<_, String>(8)?, r.get(9)?, r.get(10)?],
                    r.get::<_, Option<String>>(11)?,
                ))
            })
            .optional()?
            .ok_or_else(|| Error::invalid("the analysis no longer exists"))?;
        Ok(Analysis {
            summary,
            parameters: from_json(&parameters)?,
            input: from_json(&input)?,
            results: from_json(&results)?,
            view: view.as_deref().map(from_json).transpose()?,
        })
    }

    pub fn add_analysis(
        &mut self,
        dataset: DatasetId,
        new: &NewAnalysis<'_>,
    ) -> Result<AnalysisId> {
        let name = required(new.name, "analysis")?;
        let tx = self.begin()?;
        find(&tx, dataset)?;
        let curve = match new.source {
            Source::Outline(id) => Some(closed_curve(&curve_defs(&tx, dataset)?, id)?.clone()),
            _ => None,
        };
        tx.execute(
            "INSERT INTO analysis (dataset_id, name, description, source, curve_id, curve_name, app_version, parameters)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            (
                dataset,
                name,
                new.description,
                new.source.key(),
                curve.as_ref().map(|c| c.id),
                curve.as_ref().map(|c| &c.name),
                crate::VERSION,
                new.parameters.to_string(),
            ),
        )?;
        let id = AnalysisId(tx.last_insert_rowid());
        tx.execute(
            "INSERT INTO analysis_data (analysis_id, input, results) VALUES (?1, ?2, ?3)",
            (id, new.input.to_string(), new.results.to_string()),
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn update_analysis(&mut self, id: AnalysisId, name: &str, description: &str) -> Result<()> {
        let name = required(name, "analysis")?;
        let tx = self.begin()?;
        let changed = tx.execute(
            "UPDATE analysis SET name = ?2, description = ?3 WHERE id = ?1",
            (id, name, description),
        )?;
        expect_one(changed, "analysis")?;
        tx.commit()
    }

    /// Keeps the arrangement of the charts. The results themselves never change.
    pub fn set_analysis_view(&mut self, id: AnalysisId, view: Option<&Value>) -> Result<()> {
        let tx = self.begin()?;
        let changed = tx.execute(
            "UPDATE analysis SET view = ?2 WHERE id = ?1",
            (id, view.map(Value::to_string)),
        )?;
        expect_one(changed, "analysis")?;
        tx.commit()
    }

    pub fn remove_analysis(&mut self, id: AnalysisId) -> Result<()> {
        let tx = self.begin()?;
        let removed = tx.execute("DELETE FROM analysis WHERE id = ?1", [id])?;
        expect_one(removed, "analysis")?;
        tx.commit()
    }
}

const SUMMARY: &str =
    "id, name, description, source, curve_id, curve_name, app_version, created_at";

fn read_summary(r: &Row<'_>) -> rusqlite::Result<AnalysisSummary> {
    let source: String = r.get(3)?;
    Ok(AnalysisSummary {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        source: match source.as_str() {
            "outline" => StoredSource::Outline {
                curve: r.get(4)?,
                name: r.get(5)?,
            },
            "landmarks_and_curves" => StoredSource::LandmarksAndCurves,
            _ => StoredSource::Landmarks,
        },
        app_version: r.get(6)?,
        created_at: r.get(7)?,
    })
}

fn closed_curve(curves: &[CurveDef], id: CurveId) -> Result<&CurveDef> {
    match curves.iter().find(|c| c.id == id) {
        None => Err(Error::invalid("the curve no longer exists")),
        Some(c) if !c.closed => Err(Error::invalid("an outline is a closed curve")),
        Some(c) => Ok(c),
    }
}

fn from_json(text: &str) -> Result<Value> {
    serde_json::from_str(text)
        .map_err(|e| Error::Database(format!("a stored analysis is damaged: {e}")))
}
