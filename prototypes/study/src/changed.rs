//! The mark of a copy in which the user has changed something: a small file beside its database.
//! Whatever is in it, a copy that has one is never removed.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::time::SystemTime;

const NAME: &str = "changed";

/// Also if nobody can tell: it may hold somebody's work.
pub(crate) fn is_changed(copy: &Path) -> bool {
    !matches!(copy.join(NAME).try_exists(), Ok(false))
}

/// When that was changed first.
pub(crate) fn since(copy: &Path) -> Option<SystemTime> {
    let mark = copy.join(NAME).metadata();
    mark.and_then(|m| m.modified()).ok()
}

/// Has to be called before anything is written into the database, and nothing may be written if it
/// fails. `free` are the sets that have no list of landmarks at this moment: the first landmark
/// that is placed there makes one, and only this file still knows that it is not a list.
pub(crate) fn mark<'a>(copy: &Path, free: impl Iterator<Item = &'a str>) -> io::Result<()> {
    let name = copy.join(NAME);
    if name.try_exists()? {
        return Ok(());
    }
    // Under its name only when it is complete.
    let part = copy.join("changed.part");
    let mut file = File::create(&part)?;
    for uuid in free {
        writeln!(file, "{uuid}")?;
    }
    file.sync_all()?;
    drop(file);
    fs::rename(&part, &name)?;
    // Its new name too, where a folder can be written out like a file.
    if let Ok(folder) = File::open(copy) {
        let _ = folder.sync_all();
    }
    Ok(())
}

/// The uuids of the sets that had no list of landmarks before anything was changed.
pub(crate) fn free(copy: &Path) -> HashSet<String> {
    let text = fs::read_to_string(copy.join(NAME)).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}
