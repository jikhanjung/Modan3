//! Images and 3D models of specimens, and the files they live in.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};

use super::specimen::touch_specimen;
use super::{DatasetId, Library, SpecimenId, expect_one, remove};
use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachmentKind {
    /// The picture that landmarks are placed on.
    Image,
    /// The full-size picture, if `Image` is a reduced copy of it.
    ImageOriginal,
    /// A 3D model.
    Model,
}

impl AttachmentKind {
    const ALL: [Self; 3] = [Self::Image, Self::ImageOriginal, Self::Model];

    fn key(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::ImageOriginal => "image_original",
            Self::Model => "model",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub kind: AttachmentKind,
    /// The file name it had when it was attached.
    pub original_name: String,
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
    /// When the picture was taken, in the local time of the camera.
    pub captured_at: Option<String>,
}

/// A picture to attach.
#[derive(Debug, Clone, Copy)]
pub struct NewImage<'a> {
    /// The file that landmarks are placed on.
    pub file: &'a Path,
    /// The full-size file, if `file` is a reduced copy of it.
    pub original: Option<&'a Path>,
    /// The name the picture has for the user, not that of a temporary copy.
    pub name: &'a str,
    pub captured_at: Option<&'a str>,
}

impl Library {
    pub fn attachments(&self, specimen: SpecimenId) -> Result<Vec<Attachment>> {
        read(&self.db, &self.root, specimen)
    }

    /// Copies a picture into the library, in place of an earlier one and its original.
    pub fn attach_image(&mut self, specimen: SpecimenId, image: &NewImage<'_>) -> Result<()> {
        let mut files = vec![(AttachmentKind::Image, image.file)];
        files.extend(image.original.map(|o| (AttachmentKind::ImageOriginal, o)));
        let old = [AttachmentKind::Image, AttachmentKind::ImageOriginal];
        self.replace(specimen, &old, &files, Some(image.name), image.captured_at)
    }

    /// Copies a 3D model into the library, in place of an earlier one.
    pub fn attach_model(&mut self, specimen: SpecimenId, file: &Path) -> Result<()> {
        let kind = AttachmentKind::Model;
        self.replace(specimen, &[kind], &[(kind, file)], None, None)
    }

    /// Removes the picture and its original.
    pub fn detach_image(&mut self, specimen: SpecimenId) -> Result<()> {
        let old = [AttachmentKind::Image, AttachmentKind::ImageOriginal];
        self.replace(specimen, &old, &[], None, None)
    }

    pub fn detach_model(&mut self, specimen: SpecimenId) -> Result<()> {
        self.replace(specimen, &[AttachmentKind::Model], &[], None, None)
    }

    fn replace(
        &mut self,
        specimen: SpecimenId,
        old: &[AttachmentKind],
        new: &[(AttachmentKind, &Path)],
        name: Option<&str>,
        captured_at: Option<&str>,
    ) -> Result<()> {
        let folder = specimen_folder(&self.root, &self.specimen(specimen)?.uuid)?;
        // Before the write lock: large files take a while, and others may want to save.
        let mut copies = Vec::new();
        for (kind, file) in new {
            let mut copy = copy_into(&self.db, &folder, *kind, file)?;
            if let Some(name) = name {
                copy.name = name.to_string();
            }
            copies.push(copy);
        }
        let tx = self.begin()?;
        touch_specimen(&tx, specimen)?;
        let before = read(&tx, &tx.library.root, specimen)?;
        for file in before.into_iter().filter(|a| old.contains(&a.kind)) {
            tx.execute(
                "DELETE FROM attachment WHERE specimen_id = ?1 AND kind = ?2",
                (specimen, file.kind.key()),
            )?;
            tx.library.dropped.push(file.path);
        }
        for copy in &mut copies {
            insert_attachment(&tx, specimen, copy, captured_at)?;
            tx.library.made.push(copy.hand_over());
        }
        tx.commit()
    }

    /// Removes specimens with everything recorded for them and their files.
    pub fn remove_specimens(&mut self, ids: &[SpecimenId]) -> Result<()> {
        let tx = self.begin()?;
        for id in ids {
            let folder = specimen_folder(&tx.library.root, &uuid_of(&tx, *id)?);
            tx.execute("DELETE FROM specimen WHERE id = ?1", [id])?;
            tx.library.dropped.extend(folder);
        }
        tx.commit()
    }

    /// Removes a dataset with **everything below it**: datasets, specimens, analyses
    /// and files.
    pub fn remove_dataset(&mut self, id: DatasetId) -> Result<()> {
        let tx = self.begin()?;
        let uuids: Vec<String> = tx
            .prepare(
                "WITH RECURSIVE tree(id) AS (SELECT ?1 UNION SELECT d.id FROM dataset d JOIN tree ON d.parent_id = tree.id)
                 SELECT uuid FROM specimen WHERE dataset_id IN tree",
            )?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let removed = tx.execute("DELETE FROM dataset WHERE id = ?1", [id])?;
        expect_one(removed, "dataset")?;
        for uuid in uuids {
            let folder = specimen_folder(&tx.library.root, &uuid);
            tx.library.dropped.extend(folder);
        }
        tx.commit()
    }
}

fn read(db: &Connection, root: &Path, specimen: SpecimenId) -> Result<Vec<Attachment>> {
    let folder = specimen_folder(root, &uuid_of(db, specimen)?)?;
    let mut query = db.prepare_cached(
        "SELECT kind, original_name, token, extension, size, sha256, captured_at FROM attachment
         WHERE specimen_id = ?1 ORDER BY kind",
    )?;
    let mut rows = query.query([specimen])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let key: String = r.get(0)?;
        let Some(kind) = AttachmentKind::ALL.into_iter().find(|k| k.key() == key) else {
            continue;
        };
        let (token, extension): (String, String) = (r.get(2)?, r.get(3)?);
        out.push(Attachment {
            kind,
            original_name: r.get(1)?,
            path: folder.join(file_name(kind, &token, &extension)?),
            size: u64::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
            sha256: r.get(5)?,
            captured_at: r.get(6)?,
        });
    }
    Ok(out)
}

/// A file that has been copied into the library but is not in the database yet. It is
/// deleted again unless it is handed over.
pub(super) struct Copied {
    path: Option<PathBuf>,
    pub name: String,
    kind: AttachmentKind,
    token: String,
    extension: String,
    size: u64,
    sha256: String,
}

impl Copied {
    /// From now on whoever takes the path is responsible for the file.
    pub fn hand_over(&mut self) -> PathBuf {
        self.path.take().unwrap_or_default()
    }
}

impl Drop for Copied {
    fn drop(&mut self) {
        if let Some(path) = &self.path {
            remove(path);
        }
    }
}

/// Copies `source` under a name that was never used. Problems with `source` itself are
/// reported as [`Error::Io`] with its path.
pub(super) fn copy_into(
    db: &Connection,
    folder: &Path,
    kind: AttachmentKind,
    source: &Path,
) -> Result<Copied> {
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = source
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !is_plain(&extension) {
        return Err(Error::invalid(format!(
            "'{name}' has no usable file name extension"
        )));
    }
    let mut input = File::open(source).map_err(Error::io(source))?;
    fs::create_dir_all(folder).map_err(Error::io(folder))?;
    let token: String = db.query_row("SELECT lower(hex(randomblob(8)))", [], |r| r.get(0))?;
    let path = folder.join(file_name(kind, &token, &extension)?);
    // create_new also refuses to follow a link that somebody put there.
    let mut output = File::options()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(Error::io(&path))?;
    match copy_and_hash((&mut input, source), (&mut output, &path)) {
        Ok((size, sha256)) => Ok(Copied {
            path: Some(path),
            name,
            kind,
            token,
            extension,
            size,
            sha256,
        }),
        Err(e) => {
            drop(output);
            remove(&path);
            Err(e)
        }
    }
}

fn copy_and_hash(
    (input, source): (&mut File, &Path),
    (output, target): (&mut File, &Path),
) -> Result<(u64, String)> {
    let mut hash = Sha256::new();
    let mut size = 0;
    let mut buffer = vec![0; 1 << 16];
    loop {
        let n = input.read(&mut buffer).map_err(Error::io(source))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        output.write_all(&buffer[..n]).map_err(Error::io(target))?;
        size += n as u64;
    }
    output.sync_all().map_err(Error::io(target))?;
    // The name of the new file too, where a folder can be written out like a file.
    if let Some(folder) = target.parent().and_then(|f| File::open(f).ok()) {
        let _ = folder.sync_all();
    }
    let mut hex = String::with_capacity(64);
    for byte in hash.finalize() {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok((size, hex))
}

pub(super) fn insert_attachment(
    db: &Connection,
    specimen: SpecimenId,
    copy: &Copied,
    captured_at: Option<&str>,
) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO attachment (specimen_id, kind, token, original_name, extension, size, sha256, captured_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?
    .execute((
        specimen,
        copy.kind.key(),
        &copy.token,
        &copy.name,
        &copy.extension,
        copy.size as i64,
        &copy.sha256,
        captured_at,
    ))?;
    Ok(())
}

fn file_name(kind: AttachmentKind, token: &str, extension: &str) -> Result<String> {
    if is_plain(token) && is_plain(extension) {
        Ok(format!("{}-{token}.{extension}", kind.key()))
    } else {
        Err(Error::Database("an attachment has a damaged entry".into()))
    }
}

/// Names from the database become paths that are written and deleted, and a library may
/// come from someone else: nothing in them may lead out of its folder.
pub(super) fn specimen_folder(root: &Path, uuid: &str) -> Result<PathBuf> {
    if uuid.len() == 36 && uuid.split('-').all(is_plain) {
        Ok(root.join("files").join(uuid))
    } else {
        Err(Error::Database(
            "a specimen has a damaged identifier".into(),
        ))
    }
}

pub(super) fn is_plain(part: &str) -> bool {
    !part.is_empty() && part.len() <= 32 && part.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn uuid_of(db: &Connection, specimen: SpecimenId) -> Result<String> {
    db.query_row("SELECT uuid FROM specimen WHERE id = ?1", [specimen], |r| {
        r.get(0)
    })
    .optional()?
    .ok_or_else(|| Error::invalid("the specimen no longer exists"))
}
