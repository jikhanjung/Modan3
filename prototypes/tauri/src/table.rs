//! The table of a set: what the page shows of it, and the changes that it asks for. What a change
//! does is in prototypes/study.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError};

use modan3_study::{Change, Done, Field, GROUPS, Set};
use serde::{Deserialize, Serialize};

use crate::{Api, GONE, Result, State};

/// Everything that can be changed in a table, and what follows from it.
#[derive(Clone, Serialize)]
pub struct Table {
    pub(crate) variables: Vec<Variable>,
    /// The variable to begin with.
    grouping: Option<usize>,
    /// Name and note of each specimen.
    pub(crate) words: Vec<[String; 2]>,
}

#[derive(Clone, Serialize)]
pub(crate) struct Variable {
    pub(crate) name: String,
    taxon: bool,
    /// Whether all of its values are numbers.
    pub(crate) numeric: bool,
    /// An empty text is a place that is free.
    pub(crate) values: Vec<String>,
    /// Which of the values each specimen has.
    pub(crate) own: Vec<Option<usize>>,
    /// The values that specimens have and how many do, the most frequent first.
    pub(crate) counted: Vec<(usize, usize)>,
    /// Whether it sorts the specimens into groups.
    pub(crate) sorts: bool,
    /// The groups, if it does or somebody has chosen it, or may have before it was removed.
    pub(crate) groups: Option<Vec<Group>>,
}

/// Specimens that share a value.
#[derive(Clone, Serialize)]
pub(crate) struct Group {
    pub(crate) name: String,
    pub(crate) sign: Option<usize>,
    pub(crate) members: Vec<usize>,
}

/// A column as the page calls it: "name", "note" or the index of a variable.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Column {
    Value(usize),
    Word(Word),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Word {
    Name,
    Note,
}

/// What the page asks for; see [`Change`].
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edit {
    Fill {
        text: String,
        entries: Vec<usize>,
        fields: Vec<Column>,
    },
    /// The rows and columns from the first cell that is chosen on, and how many are chosen.
    Paste {
        text: String,
        entries: Vec<usize>,
        fields: Vec<Column>,
        chosen: [usize; 2],
    },
    Add(String),
    Rename {
        variable: usize,
        name: String,
    },
    Move {
        variable: usize,
        to: usize,
    },
    Remove(usize),
}

/// What has become of a table.
#[derive(Clone, Serialize)]
pub struct Changed {
    /// Nothing if all was like that already.
    pub(crate) table: Option<Table>,
    pub(crate) done: Option<Told>,
    /// Cells of a paste that have found no place.
    pub(crate) lost: usize,
    pub(crate) history: [bool; 2],
}

/// See [`Done`].
#[derive(Clone, Serialize)]
pub(crate) struct Told {
    pub(crate) set: u64,
    pub(crate) entry: Option<usize>,
    pub(crate) field: Option<Column>,
    pub(crate) cells: usize,
    pub(crate) places: Vec<Option<usize>>,
}

/// Variables that the page sorts by, each with its set. Their groups are always told.
pub type Kept = [(u64, usize)];

/// The number of a page, and the number of a change that it asks for, which it counts up. A page
/// that is loaded anew has another number.
pub type Turn = (u64, u64);

/// The last change that was asked for, and what came of it.
pub(crate) type Answered = Option<(Turn, Result<Changed>)>;

impl Table {
    pub(crate) fn of(set: &Set, kept: &[usize]) -> Self {
        let sorting = set.groupings();
        let variable = |(v, variable): (usize, &modan3_study::Variable)| {
            let places: HashMap<&str, usize> = variable.used().map(|(i, t)| (t, i)).collect();
            let sorts = sorting.contains(&v);
            let group = |g: modan3_study::Group| Group {
                name: g.name,
                sign: g.sign.filter(|s| *s < GROUPS),
                members: g.members,
            };
            let groups = || set.by_value(Some(v)).into_iter().map(group).collect();
            let number = |text: &str| text.parse::<f64>().is_ok_and(f64::is_finite);
            Variable {
                name: variable.name.clone(),
                taxon: variable.taxon,
                numeric: !places.is_empty() && places.keys().all(|text| number(text.trim())),
                values: variable.values.clone(),
                own: set.entries.iter().map(|e| e.values[v]).collect(),
                counted: (set.counted(v).into_iter())
                    .filter_map(|(text, n)| Some((*places.get(text)?, n)))
                    .collect(),
                sorts,
                groups: (sorts || kept.contains(&v)).then(groups),
            }
        };
        Self {
            variables: set.variables.iter().enumerate().map(variable).collect(),
            grouping: set.grouping(),
            words: (set.entries.iter())
                .map(|e| [e.name.clone(), e.note.clone()])
                .collect(),
        }
    }
}

impl From<Column> for Field {
    fn from(column: Column) -> Self {
        match column {
            Column::Value(v) => Self::Value(v),
            Column::Word(Word::Name) => Self::Name,
            Column::Word(Word::Note) => Self::Note,
        }
    }
}

impl From<Field> for Column {
    fn from(field: Field) -> Self {
        match field {
            Field::Value(v) => Self::Value(v),
            Field::Name => Self::Word(Word::Name),
            Field::Note => Self::Word(Word::Note),
        }
    }
}

fn fields(columns: Vec<Column>) -> Vec<Field> {
    columns.into_iter().map(Field::from).collect()
}

impl Edit {
    /// Also returns how many cells have found no place.
    fn change(self) -> (Change, usize) {
        let change = match self {
            Self::Fill {
                text,
                entries,
                fields: columns,
            } => Change::fill(&text, &entries, &fields(columns)),
            Self::Paste {
                text,
                entries,
                fields: columns,
                chosen,
            } => return Change::paste(&text, &entries, &fields(columns), chosen),
            Self::Add(name) => Change::Add(name),
            Self::Rename { variable, name } => Change::Rename { variable, name },
            Self::Move { variable, to } => Change::Move { variable, to },
            Self::Remove(variable) => Change::Remove(variable),
        };
        (change, 0)
    }
}

impl Changed {
    fn nothing(lost: usize, history: [bool; 2]) -> Self {
        Self {
            table: None,
            done: None,
            lost,
            history,
        }
    }

    /// `kept` still has the places from before.
    fn new(set: &Set, done: Option<Done>, lost: usize, history: [bool; 2], kept: &Kept) -> Self {
        let Some(done) = done else {
            return Self::nothing(lost, history);
        };
        let now = |k: &(u64, usize)| done.places.get(k.1).copied().flatten();
        let own = kept.iter().filter(|k| k.0 == set.id);
        let mut kept: Vec<usize> = own.filter_map(now).collect();
        // The page sorts by it again if that is one whose removal was taken back.
        kept.extend((0..set.variables.len()).filter(|v| !done.places.contains(&Some(*v))));
        Self {
            table: Some(Table::of(set, &kept)),
            done: Some(Told {
                set: done.set,
                entry: done.entry,
                field: done.field.map(Column::from),
                cells: done.cells,
                places: done.places,
            }),
            ..Self::nothing(lost, history)
        }
    }
}

impl State {
    /// Whether there is something to take back, and something to do again.
    pub(crate) fn history(&self) -> [bool; 2] {
        [false, true].map(|again| self.ledger.next(again).is_some())
    }
}

impl Api {
    /// Makes a change, one time for each `turn`. If its answer does not arrive Tauri sends the
    /// request again (scripts/ipc-protocol.js), and a variable more would be removed, or a step
    /// more taken back. That one gets the answer that was given before.
    pub fn once(&self, turn: Turn, run: impl FnOnce() -> Result<Changed>) -> Result<Changed> {
        // Held to the end: the second request may come before the first one is done.
        let mut answered = (self.answered.lock()).unwrap_or_else(PoisonError::into_inner);
        if let Some(((page, number), answer)) = &*answered
            && *page == turn.0
        {
            if *number == turn.1 {
                return answer.clone();
            }
            // The page waits for each answer, so nobody waits for this one any more.
            if *number > turn.1 {
                return Err("this change was asked for before the last one".into());
            }
        }
        let answer = run();
        *answered = Some((turn, answer.clone()));
        answer
    }

    /// Changes the table of a set. An error is for the user. The page asks for one change after
    /// the other, so they come in the order in which they were made.
    pub fn change(&self, set: u64, edit: Edit, kept: &Kept) -> Result<Changed> {
        let (change, lost) = edit.change();
        let (set, done, history) = {
            let mut state = self.state();
            let State {
                imported,
                own,
                ledger,
                ..
            } = &mut *state;
            let set = one_of(imported, own, set)?;
            // Whoever is still reading it keeps what there was before.
            let done = ledger.change(Arc::make_mut(set), change)?;
            (set.clone(), done, state.history())
        };
        Ok(Changed::new(&set, done, lost, history, kept))
    }

    /// Takes the last change of all tables back, or does the last one that was taken back
    /// `again`.
    pub fn back(&self, again: bool, kept: &Kept) -> Result<Changed> {
        let (set, done, history) = {
            let mut state = self.state();
            let Some(id) = state.ledger.next(again) else {
                return Ok(Changed::nothing(0, state.history()));
            };
            let State {
                imported,
                own,
                ledger,
                ..
            } = &mut *state;
            let set = one_of(imported, own, id)?;
            let done = ledger.back(Arc::make_mut(set), again)?;
            (set.clone(), done, state.history())
        };
        Ok(Changed::new(&set, done, 0, history, kept))
    }

    /// What the clipboard gets of cells.
    pub fn copied(&self, set: u64, entries: &[usize], columns: Vec<Column>) -> Result<String> {
        Ok(self.set(set)?.copied(entries, &fields(columns)))
    }
}

fn one_of<'a>(
    imported: &'a mut [Arc<Set>],
    own: &'a mut [Arc<Set>],
    id: u64,
) -> Result<&'a mut Arc<Set>> {
    let set = imported.iter_mut().chain(own).find(|s| s.id == id);
    set.ok_or_else(|| GONE.to_owned())
}
