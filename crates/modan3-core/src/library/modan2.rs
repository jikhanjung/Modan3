//! Copies everything from a Modan2 library, which is only read.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use rusqlite::backup::{Backup, StepResult};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Row};
use serde_json::Value;

use super::attachment::{
    AttachmentKind, Copied, copy_into, insert_attachment, is_plain, specimen_folder,
};
use super::dataset::{insert_edges, insert_polygons, set_baseline};
use super::specimen::{insert_landmark, insert_trace, insert_value, points_from_value};
use super::{
    CurveId, DatasetId, LandmarkId, Library, NEW_UUID, NOW, SpecimenId, VariableId, remove,
};
use crate::curve::MAX_SEMI_LANDMARKS;
use crate::error::{Error, Result};

/// The last Modan2 migration whose meaning is known here.
const LAST_MIGRATION: &str = "010_20261008";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub datasets: usize,
    pub specimens: usize,
    pub attachments: usize,
    /// Results that Modan2 saved. They are counted but not copied.
    pub analyses_left: usize,
    /// What could not be taken over as it was.
    pub warnings: Vec<String>,
}

impl Library {
    /// Adds every dataset of a Modan2 database to this library, or nothing at all if an
    /// error occurs. `storage` is the folder with the images and 3D models; without it,
    /// Modan2's usual one, `data` next to the database.
    ///
    /// Copying the files can take many minutes. `progress` hears how many are done and how
    /// many there are, and can stop the import. Others can use the library meanwhile.
    pub fn import_modan2(
        &mut self,
        database: &Path,
        storage: Option<&Path>,
        mut progress: impl FnMut(usize, usize) -> ControlFlow<()>,
    ) -> Result<ImportReport> {
        let old = Old::open(database)?;
        let storage = match (storage, database.parent()) {
            (Some(folder), _) => folder.to_path_buf(),
            (None, Some(folder)) => folder.join("data"),
            (None, None) => PathBuf::from("data"),
        };
        let mut files = Files::default();
        let mut report = ImportReport::default();
        files.copy(&old, &storage, self, &mut report, &mut progress)?;
        // Nobody wants to copy everything again because someone else was just saving.
        loop {
            match self.lock() {
                Err(Error::Busy) => go_on(progress(files.total, files.total))?,
                done => break done?,
            }
        }
        let tx = self.step()?;
        tx.library.made.append(&mut files.folders);
        for copy in files.of_object.values_mut().flat_map(|f| &mut f.copies) {
            copy.0.hand_over();
        }
        let mut import = Import {
            old: &old,
            tx: &tx,
            files: &files.of_object,
            report,
        };
        import.run()?;
        let report = import.report;
        tx.commit()?;
        Ok(report)
    }
}

fn go_on(answer: ControlFlow<()>) -> Result<()> {
    match answer {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(()) => Err(Error::Cancelled),
    }
}

/// A Modan2 database of any age: columns it does not have yet read as NULL.
struct Old {
    db: Connection,
    columns: HashMap<&'static str, HashSet<String>>,
}

impl Old {
    fn open(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(Error::invalid(format!(
                "there is no file {}",
                path.display()
            )));
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let source = Connection::open_with_flags(path, flags)?;
        // A copy in memory: everything is read from one moment, and Modan2 can go on saving
        // while the files are copied.
        let mut db = Connection::open_in_memory()?;
        if Backup::new(&source, &mut db)?.step(-1)? != StepResult::Done {
            return Err(Error::Busy);
        }
        db.execute_batch("PRAGMA trusted_schema = OFF")?;
        let mut columns = HashMap::new();
        for table in [
            "mddataset",
            "mdobject",
            "mdimage",
            "mdthreedmodel",
            "mdanalysis",
            "migratehistory",
        ] {
            let names: HashSet<String> = db
                .prepare("SELECT name FROM pragma_table_info(?1)")?
                .query_map([table], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            columns.insert(table, names);
        }
        let old = Self { db, columns };
        if !old.has("mddataset", "dataset_name") || !old.has("mdobject", "landmark_str") {
            return Err(Error::invalid(format!(
                "{} is not a Modan2 database",
                path.display()
            )));
        }
        Ok(old)
    }

    fn has(&self, table: &str, column: &str) -> bool {
        self.columns.get(table).is_some_and(|c| c.contains(column))
    }

    /// Every row of a table (none if there is no such table), with `columns` in order.
    fn rows<T>(
        &self,
        table: &str,
        columns: &[&str],
        rest: &str,
        read: impl Fn(&Row<'_>) -> T,
    ) -> Result<Vec<T>> {
        if !self.has(table, "id") {
            return Ok(Vec::new());
        }
        let list: Vec<String> = columns
            .iter()
            .map(|name| match name.split_once(':') {
                // Modan2 writes local times without saying so.
                Some((name, "utc")) if self.has(table, name) => {
                    format!("strftime('%Y-%m-%dT%H:%M:%fZ', {name}, 'utc')")
                }
                Some((name, _)) if self.has(table, name) => {
                    format!("strftime('%Y-%m-%dT%H:%M:%S', {name})")
                }
                None if self.has(table, name) => (*name).to_string(),
                _ => "NULL".to_string(),
            })
            .collect();
        let sql = format!("SELECT {} FROM {table} {rest}", list.join(", "));
        let mut query = self.db.prepare(&sql)?;
        let rows = query.query_map([], |r| Ok(read(r)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

struct OldDataset {
    id: i64,
    parent: Option<i64>,
    name: String,
    description: String,
    dimension: usize,
    wireframe: String,
    baseline: String,
    polygons: String,
    variables: String,
    curves: String,
    landmark_names: String,
    created_at: Option<String>,
    modified_at: Option<String>,
}

struct OldObject {
    id: i64,
    name: String,
    description: String,
    pixels_per_mm: Option<f64>,
    landmarks: Vec<Vec<Option<f64>>>,
    values: String,
    traces: String,
    anchors: String,
    created_at: Option<String>,
    modified_at: Option<String>,
}

struct OldCurve {
    key: String,
    id: CurveId,
}

/// Where in the import something happened, for the warnings.
struct Place<'a> {
    dataset: &'a str,
    object: Option<&'a str>,
}

impl std::fmt::Display for Place<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.object {
            Some(object) => write!(f, "{} / {object}", self.dataset),
            None => f.write_str(self.dataset),
        }
    }
}

/// The images and models, copied before anything is written to the database.
#[derive(Default)]
struct Files {
    /// Made so far, to be removed again if the import fails.
    folders: Vec<PathBuf>,
    of_object: HashMap<i64, ObjectFiles>,
    total: usize,
}

impl Drop for Files {
    fn drop(&mut self) {
        for folder in &self.folders {
            remove(folder);
        }
    }
}

struct ObjectFiles {
    /// The specimen will get it, since its folder has that name.
    uuid: String,
    copies: Vec<(Copied, Option<String>)>,
}

struct OldFile {
    object: i64,
    original_path: String,
    name: String,
    /// Of the full-size picture, even if Modan2 has reduced it.
    size: Option<u64>,
    captured_at: Option<String>,
}

impl Files {
    fn copy(
        &mut self,
        old: &Old,
        storage: &Path,
        library: &Library,
        report: &mut ImportReport,
        progress: &mut dyn FnMut(usize, usize) -> ControlFlow<()>,
    ) -> Result<()> {
        let datasets: HashMap<i64, String> = old
            .rows("mddataset", &["id", "dataset_name"], "", |r| {
                let id = integer(r, 0).unwrap_or(0);
                (id, name_or(&text(r, 1), || format!("Dataset {id}")))
            })?
            .into_iter()
            .collect();
        let objects: HashMap<i64, (i64, String)> = old
            .rows("mdobject", &["id", "dataset_id", "object_name"], "", |r| {
                let id = integer(r, 0).unwrap_or(0);
                let name = name_or(&text(r, 2), || id.to_string());
                (id, (integer(r, 1).unwrap_or(0), name))
            })?
            .into_iter()
            .collect();
        let mut entries = Vec::new();
        for (table, kind) in [
            ("mdimage", AttachmentKind::Image),
            ("mdthreedmodel", AttachmentKind::Model),
        ] {
            let mut by_object: BTreeMap<i64, Vec<OldFile>> = BTreeMap::new();
            for file in old.rows(
                table,
                &[
                    "object_id",
                    "original_path",
                    "original_filename",
                    "size",
                    "exifdatetime:local",
                ],
                "ORDER BY id",
                |r| OldFile {
                    object: integer(r, 0).unwrap_or(0),
                    original_path: text(r, 1),
                    name: text(r, 2),
                    size: integer(r, 3).and_then(|s| u64::try_from(s).ok()),
                    captured_at: some_text(r, 4),
                },
            )? {
                by_object.entry(file.object).or_default().push(file);
            }
            entries.extend(by_object.into_values().map(|files| (kind, files)));
        }

        self.total = entries.len();
        for (done, (kind, files)) in entries.into_iter().enumerate() {
            go_on(progress(done, self.total))?;
            let several = files.len() > 1;
            let Some(file) = files.into_iter().next() else {
                continue;
            };
            // An entry of an object or dataset that no longer exists.
            let Some((dataset, object_name)) = objects.get(&file.object) else {
                continue;
            };
            let Some(dataset_name) = datasets.get(dataset) else {
                continue;
            };
            let place = Place {
                dataset: dataset_name,
                object: Some(object_name),
            };
            if several {
                report.warnings.push(format!(
                    "{place}: several files of the same kind; Modan2 shows only the first, which is copied"
                ));
            }
            for problem in self.copy_one(library, kind, (storage, *dataset), file)? {
                report.warnings.push(format!("{place}: {problem}"));
            }
        }
        report.attachments = self.of_object.values().map(|o| o.copies.len()).sum();
        // Nothing can be stopped after this; the rest does not take long.
        go_on(progress(self.total, self.total))
    }

    /// Returns what the user should know: files that are missing or unreadable are left out.
    fn copy_one(
        &mut self,
        library: &Library,
        kind: AttachmentKind,
        (storage, dataset): (&Path, i64),
        old: OldFile,
    ) -> Result<Vec<String>> {
        // As Modan2 finds it: whatever follows the last dot of the original path.
        let extension = old.original_path.rsplit('.').next().unwrap_or_default();
        let file_name = format!("{}.{extension}", old.object);
        let folder = storage.join(dataset.to_string());
        let name = if old.name.is_empty() {
            file_name.clone()
        } else {
            old.name
        };
        if !is_plain(extension) {
            return Ok(vec![format!("'{name}' has no usable file name extension")]);
        }
        let mut problems = Vec::new();
        let mut sources = Vec::new();
        match find(storage, &folder, Path::new(&file_name), old.size) {
            Some(file) => sources.push((kind, file)),
            None => problems.push(format!(
                "the file of '{name}' is not in {}",
                folder.display()
            )),
        }
        if kind == AttachmentKind::Image {
            let archived = Path::new("originals").join(&file_name);
            if let Some(file) = find(storage, &folder, &archived, old.size) {
                sources.push((AttachmentKind::ImageOriginal, file));
            } else if let (Some((_, file)), Some(size)) = (sources.first(), old.size) {
                if size > 0 && length(file) != Some(size) {
                    problems.push(format!(
                        "the full-size original of '{name}' was not found, only a reduced copy"
                    ));
                }
            }
        }
        if sources.is_empty() {
            return Ok(problems);
        }

        let uuid = match self.of_object.get(&old.object) {
            Some(files) => files.uuid.clone(),
            None => library
                .db
                .query_row(&format!("SELECT {NEW_UUID}"), [], |r| r.get(0))?,
        };
        let target = specimen_folder(&library.root, &uuid)?;
        if self.folders.last() != Some(&target) {
            self.folders.push(target.clone());
        }
        let captured_at = old
            .captured_at
            .and_then(|date| date_taken(&sources, &date.replace('-', ":").replace('T', " ")));
        let files = self
            .of_object
            .entry(old.object)
            .or_insert_with(|| ObjectFiles {
                uuid,
                copies: Vec::new(),
            });
        for (kind, source) in sources {
            match copy_into(&library.db, &target, kind, &source) {
                Ok(mut copy) => {
                    copy.name.clone_from(&name);
                    files.copies.push((copy, captured_at.clone()));
                }
                // The rest of the library should not depend on one damaged file.
                Err(Error::Io { path, message }) if path == source => {
                    let what = match kind {
                        AttachmentKind::ImageOriginal => "the full-size original of ",
                        _ => "",
                    };
                    problems.push(format!(
                        "{what}'{name}' cannot be read and is left out ({}: {message})",
                        path.display()
                    ));
                }
                Err(e) => return Err(e),
            }
        }
        Ok(problems)
    }
}

/// A file of a specimen. When a specimen is moved to another dataset, Modan2 leaves some of its
/// files in the folder of the old one. There they count only if the size is right, since
/// files of specimens that were deleted stay behind too, and their ids were used again.
fn find(storage: &Path, folder: &Path, name: &Path, size: Option<u64>) -> Option<PathBuf> {
    let file = folder.join(name);
    if file.is_file() {
        return Some(file);
    }
    let size = size.filter(|s| *s > 0)?;
    std::fs::read_dir(storage)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path().join(name)))
        .find(|file| length(file) == Some(size))
}

fn length(file: &Path) -> Option<u64> {
    let data = std::fs::metadata(file).ok()?;
    data.is_file().then_some(data.len())
}

/// When a picture was taken, from the date that Modan2 has, both as EXIF writes it. Without a
/// date in the picture Modan2 records that of the file, which only says when it was last
/// copied. Of several dates in a picture it has the last, which may be that of an edit.
fn date_taken(sources: &[(AttachmentKind, PathBuf)], known: &str) -> Option<String> {
    let dates: Vec<String> = sources
        .iter()
        .flat_map(|(_, file)| exif_dates(file))
        .collect();
    if !dates.iter().any(|d| d == known) {
        return None;
    }
    let taken = dates.into_iter().min()?;
    Some(taken.replacen(':', "-", 2).replace(' ', "T"))
}

/// Every text of the form `2012:05:01 12:00:00` in a file. An unreadable file has none.
fn exif_dates(path: &Path) -> Vec<String> {
    const LENGTH: usize = 19;
    let mut dates = Vec::new();
    let Ok(mut file) = File::open(path) else {
        return dates;
    };
    let mut buffer = vec![0; 1 << 16];
    // The end of the previous part stays in front, for a date across the border.
    let mut kept = 0;
    while let Ok(n @ 1..) = file.read(&mut buffer[kept..]) {
        let filled = kept + n;
        let found = buffer[..filled].windows(LENGTH).filter(|w| is_date(w));
        dates.extend(found.map(|w| String::from_utf8_lossy(w).into_owned()));
        kept = filled.min(LENGTH - 1);
        buffer.copy_within(filled - kept..filled, 0);
    }
    dates
}

fn is_date(text: &[u8]) -> bool {
    let number = |range: std::ops::Range<usize>| {
        std::str::from_utf8(text.get(range)?)
            .ok()
            .filter(|t| t.bytes().all(|b| b.is_ascii_digit()))?
            .parse::<u32>()
            .ok()
    };
    let within = |range, allowed: std::ops::RangeInclusive<u32>| {
        number(range).is_some_and(|n| allowed.contains(&n))
    };
    // The cheap test first: this runs for every byte of every picture.
    text[4] == b':'
        && [(7, b':'), (10, b' '), (13, b':'), (16, b':')]
            .iter()
            .all(|(i, sign)| text[*i] == *sign)
        && within(0..4, 1980..=2100)
        && within(5..7, 1..=12)
        && within(8..10, 1..=31)
        && within(11..13, 0..=23)
        && within(14..16, 0..=59)
        && within(17..19, 0..=59)
}

fn name_or(name: &str, otherwise: impl FnOnce() -> String) -> String {
    match name.trim() {
        "" => otherwise(),
        name => name.to_string(),
    }
}

struct Import<'a> {
    old: &'a Old,
    tx: &'a Connection,
    files: &'a HashMap<i64, ObjectFiles>,
    report: ImportReport,
}

impl Import<'_> {
    fn run(&mut self) -> Result<()> {
        let newest = self.old.rows(
            "migratehistory",
            &["name"],
            "ORDER BY name DESC LIMIT 1",
            |r| text(r, 0),
        )?;
        if newest
            .first()
            .is_some_and(|name| name.as_str() > LAST_MIGRATION)
        {
            self.report.warnings.push(
                "this database was made by a newer Modan2; anything it added is not taken over"
                    .into(),
            );
        }
        let datasets = self.old.rows(
            "mddataset",
            &[
                "id",
                "parent_id",
                "dataset_name",
                "dataset_desc",
                "dimension",
                "wireframe",
                "baseline",
                "polygons",
                "propertyname_str",
                "curve_config_json",
                "landmark_name_json",
                "created_at:utc",
                "modified_at:utc",
            ],
            "ORDER BY id",
            |r| OldDataset {
                id: integer(r, 0).unwrap_or(0),
                parent: integer(r, 1),
                name: text(r, 2),
                description: text(r, 3),
                dimension: if integer(r, 4).is_some_and(|d| d >= 3) {
                    3
                } else {
                    2
                },
                wireframe: text(r, 5),
                baseline: text(r, 6),
                polygons: text(r, 7),
                variables: text(r, 8),
                curves: text(r, 9),
                landmark_names: text(r, 10),
                created_at: some_text(r, 11),
                modified_at: some_text(r, 12),
            },
        )?;
        let mut new_ids = HashMap::new();
        for old in &datasets {
            new_ids.insert(old.id, self.dataset(old)?);
        }
        self.tree(&datasets, &new_ids)?;
        self.report.analyses_left = self.old.rows("mdanalysis", &["id"], "", |_| ())?.len();
        Ok(())
    }

    fn warn(&mut self, place: &Place<'_>, message: impl std::fmt::Display) {
        self.report.warnings.push(format!("{place}: {message}"));
    }

    /// Sets the parents once every dataset exists.
    fn tree(&mut self, datasets: &[OldDataset], new_ids: &HashMap<i64, DatasetId>) -> Result<()> {
        let parents: HashMap<i64, i64> = datasets
            .iter()
            .filter_map(|d| Some((d.id, d.parent?)))
            .collect();
        for old in datasets {
            let Some(parent) = old.parent else { continue };
            // Follow the parents up; a damaged database may have a loop.
            let mut seen = HashSet::from([old.id]);
            let mut above = Some(parent);
            while let Some(id) = above {
                if !seen.insert(id) {
                    break;
                }
                above = parents.get(&id).copied();
            }
            let place = Place {
                dataset: &old.name,
                object: None,
            };
            match (new_ids.get(&old.id), new_ids.get(&parent)) {
                (Some(id), Some(parent)) if above.is_none() => {
                    self.tx.execute(
                        "UPDATE dataset SET parent_id = ?2 WHERE id = ?1",
                        (id, parent),
                    )?;
                }
                _ => self.warn(
                    &place,
                    "its parent dataset does not exist, so it is now at the top",
                ),
            }
        }
        Ok(())
    }

    fn dataset(&mut self, old: &OldDataset) -> Result<DatasetId> {
        let name = name_or(&old.name, || format!("Dataset {}", old.id));
        let place = Place {
            dataset: &name,
            object: None,
        };
        self.tx.execute(
            &format!(
                "INSERT INTO dataset (name, description, dimension, position, created_at, modified_at)
                 VALUES (?1, ?2, ?3, (SELECT coalesce(max(position) + 1, 0) FROM dataset),
                         coalesce(?4, {NOW}), coalesce(?5, ?4, {NOW}))"
            ),
            (
                &name,
                &old.description,
                old.dimension as i64,
                &old.created_at,
                &old.modified_at,
            ),
        )?;
        let id = DatasetId(self.tx.last_insert_rowid());
        self.report.datasets += 1;

        let objects = self.old.rows(
            "mdobject",
            &[
                "id",
                "object_name",
                "object_desc",
                "pixels_per_mm",
                "landmark_str",
                "property_str",
                "curve_raw_json",
                "curve_anchor_json",
                "created_at:utc",
                "modified_at:utc",
            ],
            &format!(
                "WHERE dataset_id = {} ORDER BY {}",
                old.id,
                if self.old.has("mdobject", "sequence") {
                    "sequence, id"
                } else {
                    "id"
                }
            ),
            |r| OldObject {
                id: integer(r, 0).unwrap_or(0),
                name: text(r, 1),
                description: text(r, 2),
                pixels_per_mm: real(r, 3),
                landmarks: parse_landmarks(&text(r, 4), old.dimension),
                values: text(r, 5),
                traces: text(r, 6),
                anchors: text(r, 7),
                created_at: some_text(r, 8),
                modified_at: some_text(r, 9),
            },
        )?;

        let landmarks = self.landmark_defs(id, old, &objects, &place)?;
        let curves = self.curve_defs(id, old, &place)?;
        let variables = self.variables(id, old, &objects, &place)?;
        for (position, object) in objects.iter().enumerate() {
            let object_name = name_or(&object.name, || object.id.to_string());
            let place = Place {
                dataset: &name,
                object: Some(&object_name),
            };
            let files = self.files.get(&object.id);
            let scale = object.pixels_per_mm.filter(|s| s.is_finite() && *s > 0.0);
            self.tx
                .prepare_cached(&format!(
                    "INSERT INTO specimen (dataset_id, position, name, description, pixels_per_mm, created_at, modified_at, uuid)
                     VALUES (?1, ?2, ?3, ?4, ?5, coalesce(?6, {NOW}), coalesce(?7, ?6, {NOW}), coalesce(?8, {NEW_UUID}))"
                ))?
                .execute((
                    id,
                    position as i64,
                    &object_name,
                    &object.description,
                    scale,
                    &object.created_at,
                    &object.modified_at,
                    files.map(|f| &f.uuid),
                ))?;
            let specimen = SpecimenId(self.tx.last_insert_rowid());
            self.report.specimens += 1;
            self.landmarks((specimen, id), object, &landmarks, old.dimension, &place)?;
            self.traces((specimen, id), object, &curves, old.dimension, &place)?;
            for (variable, value) in variables.iter().zip(split_list(&object.values)) {
                if !value.trim().is_empty() {
                    insert_value(self.tx, (specimen, id, *variable), value.trim())?;
                }
            }
            for (copy, captured_at) in files.iter().flat_map(|f| &f.copies) {
                insert_attachment(self.tx, specimen, copy, captured_at.as_deref())?;
            }
        }
        Ok(id)
    }

    /// One definition for each landmark position that any specimen uses or that has a
    /// name, then the baseline, edges and polygons, which Modan2 numbers from 1.
    fn landmark_defs(
        &mut self,
        id: DatasetId,
        old: &OldDataset,
        objects: &[OldObject],
        place: &Place<'_>,
    ) -> Result<Vec<LandmarkId>> {
        let names = json_list(&old.landmark_names);
        if names.is_none() {
            self.warn(place, "the landmark names are unreadable");
        }
        let names = names.unwrap_or_default();
        let used = objects.iter().map(|o| o.landmarks.len()).max().unwrap_or(0);
        let recorded = |o: &OldObject| {
            !o.landmarks.is_empty() || json_map(&o.traces).is_some_and(|t| !t.is_empty())
        };
        if names.len() > used && objects.iter().any(recorded) {
            self.warn(
                place,
                format!(
                    "{} landmarks have a name, but no specimen has more than {used}; place or remove the others before an analysis",
                    names.len()
                ),
            );
        }
        let mut ids = Vec::new();
        for position in 0..used.max(names.len()) {
            let field = |key| {
                let entry = names.get(position)?.get(key)?;
                entry.as_str().map(str::to_string)
            };
            self.tx.execute(
                "INSERT INTO landmark_def (dataset_id, position, name, description) VALUES (?1, ?2, ?3, ?4)",
                (
                    id,
                    position as i64,
                    field("name").unwrap_or_default().trim(),
                    field("desc").unwrap_or_default(),
                ),
            )?;
            ids.push(LandmarkId(self.tx.last_insert_rowid()));
        }

        let lookup = |number: &str| -> Option<LandmarkId> {
            let number: usize = number.trim().parse().ok()?;
            ids.get(number.checked_sub(1)?).copied()
        };
        let group = |text: &str| -> Option<Vec<LandmarkId>> {
            let mut corners = text.split('-').map(lookup).collect::<Option<Vec<_>>>()?;
            let mut seen = HashSet::new();
            corners.retain(|c| seen.insert(*c));
            Some(corners)
        };
        let mut skipped = Vec::new();

        let mut edges = Vec::new();
        for item in split_list(&old.wireframe).filter(|e| !e.trim().is_empty()) {
            match group(item).as_deref() {
                Some([a, b]) => edges.push([*a, *b]),
                _ => skipped.push(format!("edge {}", item.trim())),
            }
        }
        insert_edges(self.tx, id, &edges)?;

        let mut polygons = Vec::new();
        for item in split_list(&old.polygons).filter(|p| !p.trim().is_empty()) {
            match group(item) {
                Some(corners) if corners.len() >= 3 => polygons.push(corners),
                _ => skipped.push(format!("polygon {}", item.trim())),
            }
        }
        insert_polygons(self.tx, id, &polygons)?;

        if !old.baseline.trim().is_empty() {
            let baseline = group(&old.baseline.replace(',', "-"));
            match baseline.filter(|b| (2..=3).contains(&b.len())) {
                Some(baseline) => set_baseline(self.tx, id, &baseline)?,
                None => skipped.push(format!("baseline {}", old.baseline.trim())),
            }
        }
        if !skipped.is_empty() {
            self.warn(
                place,
                format!(
                    "left out, because they do not refer to landmarks that exist: {}",
                    skipped.join(", ")
                ),
            );
        }
        Ok(ids)
    }

    fn curve_defs(
        &mut self,
        id: DatasetId,
        old: &OldDataset,
        place: &Place<'_>,
    ) -> Result<Vec<OldCurve>> {
        let Some(entries) = json_list(&old.curves) else {
            self.warn(place, "the curve settings are unreadable");
            return Ok(Vec::new());
        };
        let mut curves = Vec::new();
        for (position, entry) in entries.iter().enumerate() {
            let field = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default();
            let old_count = entry.get("n").and_then(Value::as_i64).unwrap_or(0);
            let count = old_count.clamp(2, MAX_SEMI_LANDMARKS as i64);
            if count != old_count {
                self.warn(
                    place,
                    format!(
                        "curve {} had {old_count} semi-landmarks and now has {count}",
                        position + 1
                    ),
                );
            }
            // Modan2 has open curves only.
            self.tx.execute(
                "INSERT INTO curve_def (dataset_id, position, name, description, closed, semi_landmarks)
                 VALUES (?1, ?2, ?3, ?4, 0, ?5)",
                (id, position as i64, field("name").trim(), field("desc"), count),
            )?;
            curves.push(OldCurve {
                key: field("id").to_string(),
                id: CurveId(self.tx.last_insert_rowid()),
            });
        }
        Ok(curves)
    }

    /// The names, made unique, and one more for each column of values without a name.
    fn variables(
        &mut self,
        id: DatasetId,
        old: &OldDataset,
        objects: &[OldObject],
        place: &Place<'_>,
    ) -> Result<Vec<VariableId>> {
        let mut names: Vec<String> = split_list(&old.variables)
            .map(|n| n.trim().to_string())
            .collect();
        let columns = objects
            .iter()
            .filter_map(|o| {
                split_list(&o.values)
                    .collect::<Vec<_>>()
                    .iter()
                    .rposition(|v| !v.trim().is_empty())
            })
            .max()
            .map_or(0, |last| last + 1);
        names.resize(names.len().max(columns), String::new());
        let mut taken: HashSet<String> = HashSet::new();
        let mut ids = Vec::new();
        for (position, name) in names.iter().enumerate() {
            let base = match name.as_str() {
                "" => format!("Variable {}", position + 1),
                name => name.to_string(),
            };
            let mut unique = base.clone();
            let mut n = 2;
            // Also not a name that a later column has by itself.
            while taken.contains(&unique) || (unique != *name && names.contains(&unique)) {
                unique = format!("{base} ({n})");
                n += 1;
            }
            self.tx.execute(
                "INSERT INTO variable (dataset_id, position, name) VALUES (?1, ?2, ?3)",
                (id, position as i64, &unique),
            )?;
            let merged = merged_values(objects, position);
            if !merged.is_empty() {
                self.warn(
                    place,
                    format!(
                        "variable {unique}: Modan2 told values apart by spaces around them; now the same: {}",
                        merged.join(", ")
                    ),
                );
            }
            taken.insert(unique);
            ids.push(VariableId(self.tx.last_insert_rowid()));
        }
        Ok(ids)
    }

    fn landmarks(
        &mut self,
        (specimen, dataset): (SpecimenId, DatasetId),
        object: &OldObject,
        defs: &[LandmarkId],
        dimension: usize,
        place: &Place<'_>,
    ) -> Result<()> {
        if object.landmarks.iter().any(|at| at.len() > dimension) {
            self.warn(
                place,
                format!("landmarks had more than {dimension} coordinates; the others are left out"),
            );
        }
        for (def, at) in defs.iter().zip(&object.landmarks) {
            let coordinate = |i: usize| {
                if i < dimension {
                    at.get(i).copied().flatten()
                } else {
                    None
                }
            };
            let at = [coordinate(0), coordinate(1), coordinate(2)];
            let missing = at[..dimension].iter().any(Option::is_none);
            insert_landmark(self.tx, (specimen, dataset, *def), missing, at)?;
        }
        Ok(())
    }

    fn traces(
        &mut self,
        (specimen, dataset): (SpecimenId, DatasetId),
        object: &OldObject,
        curves: &[OldCurve],
        dimension: usize,
        place: &Place<'_>,
    ) -> Result<()> {
        let Some(traces) = json_map(&object.traces) else {
            self.warn(place, "the traced curves are unreadable");
            return Ok(());
        };
        let anchors = json_map(&object.anchors).unwrap_or_else(|| {
            self.warn(place, "the clicked points of the curves are unreadable");
            serde_json::Map::new()
        });
        for (key, trace) in &traces {
            let curve = curves.iter().find(|c| c.key == *key);
            // Modan2 treats a single point like no trace.
            let points = points_from_value(trace, dimension).filter(|p| p.len() >= 2);
            match (curve, points) {
                (Some(curve), Some(points)) => {
                    let anchors = anchors
                        .get(key)
                        .and_then(|a| points_from_value(a, dimension));
                    insert_trace(
                        self.tx,
                        (specimen, dataset, curve.id),
                        &points,
                        anchors.as_ref(),
                    )?;
                }
                _ => self.warn(
                    place,
                    format!("the trace '{key}' cannot be used and is left out"),
                ),
            }
        }
        Ok(())
    }
}

/// The values of one variable that were several before the spaces around them went.
fn merged_values(objects: &[OldObject], position: usize) -> Vec<&str> {
    let mut written: BTreeMap<&str, HashSet<&str>> = BTreeMap::new();
    for value in objects
        .iter()
        .filter_map(|o| split_list(&o.values).nth(position))
    {
        written.entry(value.trim()).or_default().insert(value);
    }
    written
        .into_iter()
        .filter(|(value, forms)| !value.is_empty() && forms.len() > 1)
        .map(|(value, _)| value)
        .collect()
}

/// Reads `landmark_str` as Modan2 does: one landmark per line, separated by tabs, commas
/// or spaces. Anything that is not a number is a missing coordinate. Every landmark gets
/// at least `dimension` coordinates.
fn parse_landmarks(text: &str, dimension: usize) -> Vec<Vec<Option<f64>>> {
    let number = |field: &str| field.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    text.split('\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut at: Vec<_> = if line.contains('\t') {
                line.split('\t').map(number).collect()
            } else if line.contains(',') {
                line.split(',').map(number).collect()
            } else {
                line.split_whitespace().map(number).collect()
            };
            while at.len() > dimension && at.last().is_some_and(Option::is_none) {
                at.pop();
            }
            at.resize(at.len().max(dimension), None);
            at
        })
        .collect()
}

/// The parts of a comma-separated list; none for an empty text.
fn split_list(text: &str) -> impl Iterator<Item = &str> {
    text.split(',')
        .take(if text.is_empty() { 0 } else { usize::MAX })
}

/// `None` if there is something, but not a JSON list.
fn json_list(text: &str) -> Option<Vec<Value>> {
    match read_json(text)? {
        Value::Null => Some(Vec::new()),
        Value::Array(list) => Some(list),
        _ => None,
    }
}

/// `None` if there is something, but not a JSON object.
fn json_map(text: &str) -> Option<serde_json::Map<String, Value>> {
    match read_json(text)? {
        Value::Null => Some(serde_json::Map::new()),
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn read_json(text: &str) -> Option<Value> {
    if text.trim().is_empty() {
        return Some(Value::Null);
    }
    serde_json::from_str(text).ok()
}

// SQLite does not enforce the column types that Modan2 declared, so every value is read
// as whatever it is.

fn some_text(r: &Row<'_>, i: usize) -> Option<String> {
    match r.get_ref(i).ok()? {
        ValueRef::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Integer(v) => Some(v.to_string()),
        ValueRef::Real(v) => Some(v.to_string()),
        ValueRef::Null | ValueRef::Blob(_) => None,
    }
}

fn text(r: &Row<'_>, i: usize) -> String {
    some_text(r, i).unwrap_or_default()
}

fn real(r: &Row<'_>, i: usize) -> Option<f64> {
    some_text(r, i)?.trim().parse().ok()
}

fn integer(r: &Row<'_>, i: usize) -> Option<i64> {
    some_text(r, i)?.trim().parse().ok()
}
