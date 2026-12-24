//! What an import could not take over as it was.

use std::fmt;
use std::path::PathBuf;

/// Something the user should know, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportWarning {
    /// `None` if it concerns the whole library.
    pub dataset: Option<String>,
    /// `None` if it concerns the whole dataset.
    pub specimen: Option<String>,
    pub problem: ImportProblem,
}

/// Each with what a message in any language needs. The English one is `to_string`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ImportProblem {
    /// Whatever a newer Modan2 has added is not taken over.
    NewerModan2,
    /// Modan2 shows only the first picture or model of a specimen. Only that one is copied.
    SeveralFiles,
    NoExtension {
        file: String,
    },
    FileMissing {
        file: String,
        folder: PathBuf,
    },
    /// Only the reduced copy that Modan2 works with is there.
    OriginalMissing {
        file: String,
    },
    FileUnreadable {
        file: String,
        /// Whether it is the full-size original of a picture.
        original: bool,
        path: PathBuf,
        message: String,
    },
    ParentMissing,
    LandmarkNamesUnreadable,
    /// More landmarks have a name than any specimen has.
    LandmarksUnused {
        named: usize,
        used: usize,
    },
    /// Edges, polygons or a baseline with landmarks that do not exist, as Modan2 writes them.
    Dangling(Vec<Dangling>),
    CurvesUnreadable,
    SemiLandmarks {
        /// Counted from 1.
        curve: usize,
        before: i64,
        now: i64,
    },
    /// Values that differed only in the spaces around them.
    ValuesMerged {
        variable: String,
        values: Vec<String>,
    },
    TooManyCoordinates {
        dimension: usize,
    },
    TracesUnreadable,
    AnchorsUnreadable,
    TraceUnusable {
        curve: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dangling {
    Edge(String),
    Polygon(String),
    Baseline(String),
}

impl fmt::Display for ImportWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(dataset) = &self.dataset {
            f.write_str(dataset)?;
            if let Some(specimen) = &self.specimen {
                write!(f, " / {specimen}")?;
            }
            f.write_str(": ")?;
        }
        self.problem.fmt(f)
    }
}

impl fmt::Display for ImportProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NewerModan2 => f.write_str(
                "this database was made by a newer Modan2; anything it added is not taken over",
            ),
            Self::SeveralFiles => f.write_str(
                "several files of the same kind; Modan2 shows only the first, which is copied",
            ),
            Self::NoExtension { file } => {
                write!(f, "'{file}' has no usable file name extension")
            }
            Self::FileMissing { file, folder } => {
                write!(f, "the file of '{file}' is not in {}", folder.display())
            }
            Self::OriginalMissing { file } => write!(
                f,
                "the full-size original of '{file}' was not found, only a reduced copy"
            ),
            Self::FileUnreadable {
                file,
                original,
                path,
                message,
            } => {
                let what = if *original {
                    "the full-size original of "
                } else {
                    ""
                };
                write!(
                    f,
                    "{what}'{file}' cannot be read and is left out ({}: {message})",
                    path.display()
                )
            }
            Self::ParentMissing => {
                f.write_str("its parent dataset does not exist, so it is now at the top")
            }
            Self::LandmarkNamesUnreadable => f.write_str("the landmark names are unreadable"),
            Self::LandmarksUnused { named, used } => write!(
                f,
                "{named} landmarks have a name, but no specimen has more than {used}; place or remove the others before an analysis"
            ),
            Self::Dangling(items) => {
                f.write_str("left out, because they do not refer to landmarks that exist: ")?;
                for (i, item) in items.iter().enumerate() {
                    let (what, text) = match item {
                        Dangling::Edge(text) => ("edge", text),
                        Dangling::Polygon(text) => ("polygon", text),
                        Dangling::Baseline(text) => ("baseline", text),
                    };
                    let comma = if i > 0 { ", " } else { "" };
                    write!(f, "{comma}{what} {text}")?;
                }
                Ok(())
            }
            Self::CurvesUnreadable => f.write_str("the curve settings are unreadable"),
            Self::SemiLandmarks { curve, before, now } => write!(
                f,
                "curve {curve} had {before} semi-landmarks and now has {now}"
            ),
            Self::ValuesMerged { variable, values } => write!(
                f,
                "variable {variable}: Modan2 told values apart by spaces around them; now the same: {}",
                values.join(", ")
            ),
            Self::TooManyCoordinates { dimension } => write!(
                f,
                "landmarks had more than {dimension} coordinates; the others are left out"
            ),
            Self::TracesUnreadable => f.write_str("the traced curves are unreadable"),
            Self::AnchorsUnreadable => {
                f.write_str("the clicked points of the curves are unreadable")
            }
            Self::TraceUnusable { curve } => {
                write!(f, "the trace '{curve}' cannot be used and is left out")
            }
        }
    }
}
