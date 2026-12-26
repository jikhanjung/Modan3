//! The table of a set: what is written in its cells, every change to them and to the variables,
//! and taking changes back.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use crate::Set;
use crate::set::{Variable, is_taxon, next_id};

/// A column that can be written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Name,
    Note,
    /// An index into [`Set::variables`].
    Value(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub entry: usize,
    pub field: Field,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Of two texts for one cell the last one counts. An empty one takes a value away, and a
    /// specimen keeps its name. Of a note the user has seen one line, and the line breaks stay
    /// wherever the words around them do.
    Write(Vec<Cell>),
    /// The same with texts from the clipboard, see [`Change::paste`]. Each of them takes the place
    /// of the whole text that was there, so a note comes with its own line breaks.
    Paste(Vec<Cell>),
    /// A new variable after the others, without values.
    Add(String),
    Rename {
        variable: usize,
        name: String,
    },
    /// `to` is where it is afterwards.
    Move {
        variable: usize,
        to: usize,
    },
    /// With its value in every specimen.
    Remove(usize),
}

/// What a change has done, for all who remember a place in the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    /// [`Set::id`]
    pub set: u64,
    /// The cell to show, or the variable if it is about one. Nothing if that was removed.
    pub entry: Option<usize>,
    pub field: Option<Field>,
    /// How many cells there are to show.
    pub cells: usize,
    /// Where each variable that there was before is now.
    pub places: Vec<Option<usize>>,
}

/// A variable and which of its values each specimen has.
#[derive(Debug, Clone, PartialEq)]
struct Column {
    variable: Variable,
    own: Vec<Option<usize>>,
}

/// Something to be done that is known to be possible.
#[derive(Debug, Clone)]
enum Step {
    Put {
        columns: Vec<(usize, Column)>,
        /// Names and notes.
        words: Vec<Cell>,
        first: (usize, Field),
        cells: usize,
    },
    Insert(usize, Column),
    Rename(usize, String),
    Move(usize, usize),
    Remove(usize),
}

/// What a change has written, for the keeper of the copy. Variables go by their keys.
#[derive(Debug, Default)]
pub(crate) struct Edit {
    /// All of them with their names in their order, if any of that is different now.
    pub variables: Option<Vec<(u64, String)>>,
    /// Specimen, variable and the text that is there now.
    pub values: Vec<(usize, u64, String)>,
    /// Names and notes.
    pub words: Vec<Cell>,
}

/// The changes of all sets in the order in which they were made. What changes in a copy on the
/// shelf is also written into it, beside the window: see [`Set::saving`].
#[derive(Debug, Default)]
pub struct Ledger {
    past: Vec<(u64, Step)>,
    undone: Vec<(u64, Step)>,
}

/// More changes than this are not kept.
const KEPT: usize = 200;

impl Ledger {
    /// Makes a change. `None` if everything was like that already. An error is for the user, and
    /// then nothing has changed.
    pub fn change(&mut self, set: &mut Set, change: Change) -> Result<Option<Done>, String> {
        set.writable()?;
        let Some(step) = set.step(change)? else {
            return Ok(None);
        };
        let (back, done) = set.take(step);
        set.keep_table(|set| set.edit(&back));
        self.undone.clear();
        self.past.push((set.id, back));
        if self.past.len() > KEPT {
            self.past.remove(0);
        }
        Ok(Some(done))
    }

    /// The set whose change is taken back next, or done again.
    pub fn next(&self, again: bool) -> Option<u64> {
        let steps = if again { &self.undone } else { &self.past };
        steps.last().map(|s| s.0)
    }

    /// Takes the last change back, or does the last one that was taken back `again`. `set` is the
    /// one that [`Ledger::next`] names; with another one nothing happens. An error is as for
    /// [`Ledger::change`].
    pub fn back(&mut self, set: &mut Set, again: bool) -> Result<Option<Done>, String> {
        set.writable()?;
        let (from, to) = if again {
            (&mut self.undone, &mut self.past)
        } else {
            (&mut self.past, &mut self.undone)
        };
        let Some((id, step)) = from.pop_if(|s| s.0 == set.id) else {
            return Ok(None);
        };
        let (back, done) = set.take(step);
        set.keep_table(|set| set.edit(&back));
        to.push((id, back));
        Ok(Some(done))
    }

    /// Forgets the changes of all sets but those that are `known`.
    pub fn retain(&mut self, known: impl Fn(u64) -> bool) {
        self.past.retain(|s| known(s.0));
        self.undone.retain(|s| known(s.0));
    }
}

impl Change {
    /// Writes nothing into cells. Names stay.
    pub fn clear(entries: &[usize], fields: &[Field]) -> Self {
        Self::fill("", entries, fields)
    }

    /// Writes the same into cells.
    pub fn fill(text: &str, entries: &[usize], fields: &[Field]) -> Self {
        Self::Write(filled(text, entries, fields))
    }

    /// Writes what a spreadsheet has put on the clipboard. `entries` and `fields` are the rows and
    /// columns as they are shown, from the upper left cell on that is chosen; `chosen` says how
    /// many rows and columns are. A single text goes into all of these. Also returns how many
    /// cells have found no place.
    pub fn paste(
        text: &str,
        entries: &[usize],
        fields: &[Field],
        chosen: [usize; 2],
    ) -> (Self, usize) {
        let rows = rows(text);
        if let [row] = &rows[..]
            && let [only] = &row[..]
        {
            let entries = &entries[..chosen[0].clamp(1, entries.len().max(1)).min(entries.len())];
            let fields = &fields[..chosen[1].clamp(1, fields.len().max(1)).min(fields.len())];
            return (Self::Paste(filled(only, entries, fields)), 0);
        }
        let all: usize = rows.iter().map(Vec::len).sum();
        let mut cells = Vec::new();
        for (row, entry) in rows.into_iter().zip(entries) {
            cells.extend(row.into_iter().zip(fields).map(|(text, field)| Cell {
                entry: *entry,
                field: *field,
                text,
            }));
        }
        let lost = all - cells.len();
        (Self::Paste(cells), lost)
    }
}

fn filled(text: &str, entries: &[usize], fields: &[Field]) -> Vec<Cell> {
    let cell = |entry: &usize, field: &Field| Cell {
        entry: *entry,
        field: *field,
        text: text.to_owned(),
    };
    let row = |e| fields.iter().map(move |f| cell(e, f));
    entries.iter().flat_map(row).collect()
}

impl Set {
    /// What is written in a cell.
    pub fn text(&self, entry: usize, field: Field) -> &str {
        let Some(e) = self.entries.get(entry) else {
            return "";
        };
        match field {
            Field::Name => &e.name,
            Field::Note => &e.note,
            Field::Value(v) => {
                let value = e.values.get(v).copied().flatten();
                value.map_or("", |i| &self.variables[v].values[i])
            }
        }
    }

    /// The same as the windows show it, and as they open it to be changed: in one line.
    pub fn line(&self, entry: usize, field: Field) -> Cow<'_, str> {
        let text = self.text(entry, field);
        if text.contains(['\t', '\n', '\r']) || text.trim() != text {
            Cow::Owned(clean(text))
        } else {
            Cow::Borrowed(text)
        }
    }

    /// Cells as spreadsheets take them from the clipboard.
    pub fn copied(&self, entries: &[usize], fields: &[Field]) -> String {
        let quoted = |text: &str| {
            // Only then they would read something else.
            if text.starts_with('"') || text.contains(['\t', '\n', '\r']) {
                format!("\"{}\"", text.replace('"', "\"\""))
            } else {
                text.to_owned()
            }
        };
        let row = |entry: &usize| {
            let cells = fields.iter().map(|f| quoted(self.text(*entry, *f)));
            cells.collect::<Vec<_>>().join("\t")
        };
        let mut rows: Vec<String> = entries.iter().map(row).collect();
        // Nobody would see an empty last row without an end of its own.
        if rows.last().is_some_and(String::is_empty) {
            rows.push(String::new());
        }
        rows.join("\n")
    }

    /// The values of a variable with the number of specimens that have them, the most frequent
    /// first.
    pub fn counted(&self, variable: usize) -> Vec<(&str, usize)> {
        let Some(v) = self.variables.get(variable) else {
            return Vec::new();
        };
        let mut count = vec![0; v.values.len()];
        for value in self.entries.iter().filter_map(|e| e.values[variable]) {
            count[value] += 1;
        }
        let mut all: Vec<_> = v.used().map(|(i, text)| (text, count[i])).collect();
        all.sort_unstable_by_key(|(text, n)| (Reverse(*n), *text));
        all
    }

    /// Checks a change. `None` if there is nothing to do.
    fn step(&self, change: Change) -> Result<Option<Step>, String> {
        let there = |variable: usize| {
            let known = variable < self.variables.len();
            known.then_some(()).ok_or("이 변수는 이제 없습니다.")
        };
        Ok(match change {
            Change::Write(cells) => return self.written(cells, noted),
            Change::Paste(cells) => return self.written(cells, pasted),
            Change::Add(name) => {
                let name = self.free_name(&name, None)?;
                let column = Column {
                    variable: Variable {
                        taxon: is_taxon(&name),
                        name,
                        values: Vec::new(),
                        key: next_id(),
                    },
                    own: vec![None; self.entries.len()],
                };
                Some(Step::Insert(self.variables.len(), column))
            }
            Change::Rename { variable, name } => {
                there(variable)?;
                let name = self.free_name(&name, Some(variable))?;
                (name != self.variables[variable].name).then_some(Step::Rename(variable, name))
            }
            Change::Move { variable, to } => {
                there(variable)?;
                there(to)?;
                (variable != to).then_some(Step::Move(variable, to))
            }
            Change::Remove(variable) => {
                there(variable)?;
                Some(Step::Remove(variable))
            }
        })
    }

    /// The name of a variable as it is kept.
    fn free_name(&self, name: &str, own: Option<usize>) -> Result<String, String> {
        let name = clean(name);
        if name.is_empty() {
            return Err("변수에는 이름이 있어야 합니다.".to_owned());
        }
        let taken = |(i, v): (usize, &Variable)| Some(i) != own && v.name == name;
        if self.variables.iter().enumerate().any(taken) {
            return Err("같은 이름의 변수가 이미 있습니다.".to_owned());
        }
        Ok(name)
    }

    /// `note` makes the new one from the old one and what was written.
    fn written(
        &self,
        cells: Vec<Cell>,
        note: fn(&str, &str) -> String,
    ) -> Result<Option<Step>, String> {
        let known = |c: &Cell| {
            let field = !matches!(c.field, Field::Value(v) if v >= self.variables.len());
            field && c.entry < self.entries.len()
        };
        if !cells.iter().all(known) {
            return Err("이 칸은 이제 없습니다.".to_owned());
        }
        let first = cells.first().map(|c| (c.entry, c.field));
        let mut nameless = false;
        let mut texts: HashMap<(usize, Field), String> = HashMap::new();
        for cell in cells {
            let old = self.text(cell.entry, cell.field);
            // What an import brought may hold more than one line: that is not a change.
            let text = match cell.field {
                Field::Note => note(old, &cell.text),
                _ => clean(&cell.text),
            };
            if cell.field == Field::Name && text.is_empty() {
                nameless = true;
                continue;
            }
            texts.insert((cell.entry, cell.field), text);
        }
        let count = texts.len();
        let mut words = Vec::new();
        let mut values: HashMap<usize, HashMap<usize, String>> = HashMap::new();
        for ((entry, field), text) in texts {
            let old = self.text(entry, field);
            match field {
                _ if text == old => {}
                Field::Name | Field::Value(_) if text == clean(old) => {}
                Field::Value(v) => drop(values.entry(v).or_default().insert(entry, text)),
                Field::Name | Field::Note => words.push(Cell { entry, field, text }),
            }
        }
        let columns: Vec<(usize, Column)> = values
            .into_iter()
            .map(|(v, texts)| (v, self.column(v).with(texts)))
            .collect();
        match first {
            Some(first) if !words.is_empty() || !columns.is_empty() => Ok(Some(Step::Put {
                columns,
                words,
                first,
                cells: count,
            })),
            _ if nameless => Err("표본에는 이름이 있어야 합니다.".to_owned()),
            _ => Ok(None),
        }
    }

    fn column(&self, variable: usize) -> Column {
        Column {
            variable: self.variables[variable].clone(),
            own: self.entries.iter().map(|e| e.values[variable]).collect(),
        }
    }

    /// Does a step. Also returns the one that takes it back.
    fn take(&mut self, step: Step) -> (Step, Done) {
        let count = self.variables.len();
        let mut places: Vec<Option<usize>> = (0..count).map(Some).collect();
        let (mut entry, mut cells) = (None, 0);
        let (back, field) = match step {
            Step::Put {
                mut columns,
                mut words,
                first,
                cells: all,
            } => {
                for (v, column) in &mut columns {
                    let old = self.column(*v);
                    self.put(*v, std::mem::replace(column, old));
                }
                for word in &mut words {
                    let own = &mut self.entries[word.entry];
                    let own = if word.field == Field::Name {
                        &mut own.name
                    } else {
                        &mut own.note
                    };
                    std::mem::swap(own, &mut word.text);
                }
                (entry, cells) = (Some(first.0), all);
                let back = Step::Put {
                    columns,
                    words,
                    first,
                    cells,
                };
                (back, Some(first.1))
            }
            Step::Insert(at, column) => {
                self.variables.insert(at, column.variable);
                for (e, value) in self.entries.iter_mut().zip(column.own) {
                    e.values.insert(at, value);
                }
                places = (0..count).map(|v| Some(v + usize::from(v >= at))).collect();
                (Step::Remove(at), Some(Field::Value(at)))
            }
            Step::Remove(at) => {
                let column = self.column(at);
                self.variables.remove(at);
                for e in &mut self.entries {
                    e.values.remove(at);
                }
                let place = |v: usize| (v != at).then(|| v - usize::from(v > at));
                places = (0..count).map(place).collect();
                (Step::Insert(at, column), None)
            }
            Step::Rename(at, name) => {
                let variable = &mut self.variables[at];
                variable.taxon = is_taxon(&name);
                let old = std::mem::replace(&mut variable.name, name);
                (Step::Rename(at, old), Some(Field::Value(at)))
            }
            Step::Move(from, to) => {
                let variable = self.variables.remove(from);
                self.variables.insert(to, variable);
                for e in &mut self.entries {
                    let value = e.values.remove(from);
                    e.values.insert(to, value);
                }
                let mut order: Vec<usize> = (0..count).collect();
                let moved = order.remove(from);
                order.insert(to, moved);
                for (now, before) in order.into_iter().enumerate() {
                    places[before] = Some(now);
                }
                (Step::Move(to, from), Some(Field::Value(to)))
            }
        };
        let done = Done {
            set: self.id,
            entry,
            field,
            cells,
            places,
        };
        (back, done)
    }

    /// What a step has written, going by the one that takes it back.
    fn edit(&self, back: &Step) -> Edit {
        let mut edit = Edit::default();
        let mut write = |variable: usize, old: &dyn Fn(usize) -> String| {
            for entry in 0..self.entries.len() {
                // By the texts: a new value takes the index of one that nobody has any more.
                let text = self.text(entry, Field::Value(variable));
                if text != old(entry) {
                    let key = self.variables[variable].key;
                    edit.values.push((entry, key, text.to_owned()));
                }
            }
        };
        match back {
            Step::Put { columns, words, .. } => {
                for (v, column) in columns {
                    write(*v, &|entry| column.text(entry).to_owned());
                }
                edit.words = (words.iter())
                    .map(|w| Cell {
                        text: self.text(w.entry, w.field).to_owned(),
                        ..w.clone()
                    })
                    .collect();
                return edit;
            }
            // It has just come, or come back with its values.
            Step::Remove(at) => write(*at, &|_| String::new()),
            Step::Insert(..) | Step::Rename(..) | Step::Move(..) => {}
        }
        let all = self.variables.iter().map(|v| (v.key, v.name.clone()));
        edit.variables = Some(all.collect());
        edit
    }

    fn put(&mut self, variable: usize, column: Column) {
        self.variables[variable] = column.variable;
        for (e, value) in self.entries.iter_mut().zip(column.own) {
            e.values[variable] = value;
        }
    }
}

impl Column {
    fn text(&self, entry: usize) -> &str {
        let value = self.own.get(entry).copied().flatten();
        value.map_or("", |i| &self.variable.values[i])
    }

    /// With other texts for some specimens. The other values keep their places, and with them
    /// their marks and colours: a new one takes the place of one that nobody has any more, or
    /// comes last.
    fn with(mut self, mut texts: HashMap<usize, String>) -> Self {
        let values = &mut self.variable.values;
        let own = self.own.iter().enumerate();
        let wanted: Vec<String> = own
            .map(|(i, old)| {
                let old = || old.map(|v| values[v].clone()).unwrap_or_default();
                texts.remove(&i).unwrap_or_else(old)
            })
            .collect();
        let used: HashSet<&str> = wanted.iter().map(String::as_str).collect();
        for value in values.iter_mut().filter(|v| !used.contains(v.as_str())) {
            value.clear();
        }
        let mut place: HashMap<String, usize> = (values.iter().enumerate())
            .filter(|(_, v)| !v.is_empty())
            .map(|(i, v)| (v.clone(), i))
            .collect();
        for (own, text) in self.own.iter_mut().zip(wanted) {
            *own = if text.is_empty() {
                None
            } else if let Some(at) = place.get(&text) {
                Some(*at)
            } else {
                let free = values.iter().position(String::is_empty);
                let at = free.unwrap_or(values.len());
                if at == values.len() {
                    values.push(String::new());
                }
                values[at].clone_from(&text);
                place.insert(text, at);
                Some(at)
            };
        }
        while values.last().is_some_and(String::is_empty) {
            values.pop();
        }
        self
    }
}

/// A text as it is kept: in one line, without room around it.
fn clean(text: &str) -> String {
    let lines = text.split(['\t', '\n', '\r']).map(str::trim);
    lines
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The note that takes the place of an old one when `new` is pasted over it: that text as it is,
/// unless the user would see no difference and the new one has no lines of its own.
fn pasted(old: &str, new: &str) -> String {
    let unix = |text: &str| text.replace("\r\n", "\n");
    let same = if new.contains(['\t', '\n', '\r']) {
        unix(new) == unix(old)
    } else {
        clean(new) == clean(old)
    };
    if same { old } else { new }.to_owned()
}

/// The note that takes the place of an old one when the user has changed it to `new`. The old one
/// is shown in one line, so its line breaks stay wherever one of the words beside them is the same,
/// or both are but for corrections. If the new one has some, the user has seen them.
fn noted(old: &str, new: &str) -> String {
    if new.contains(['\n', '\r']) {
        return pasted(old, new);
    }
    let new = clean(new);
    if new == clean(old) {
        return old.to_owned();
    }
    let ((was, breaks), (now, mut gaps)) = (words(old.trim()), words(&new));
    let places = places(&was, &now);
    let lines = |gap: &str| gap.contains(['\t', '\n', '\r']);
    for (i, own) in breaks.into_iter().enumerate().filter(|(_, own)| lines(own)) {
        let behind = places[i];
        let before = places[i + 1].and_then(|place| place.checked_sub(1));
        let same = |i: usize| places[i].is_some_and(|place| was[i] == now[place]);
        let place = if same(i) || behind == before {
            behind
        } else {
            before.filter(|_| same(i + 1))
        };
        if let Some(gap) = place.and_then(|place| gaps.get_mut(place))
            && !lines(gap)
        {
            *gap = own;
        }
    }
    // The room around the whole note is not shown either.
    let front = old.len() - old.trim_start().len();
    let front = if was.first() == now.first() { front } else { 0 };
    let back = if was.last() == now.last() {
        old.trim_end().len()
    } else {
        old.len()
    };
    let gaps = gaps.into_iter().chain([""]);
    let text = now.iter().zip(gaps).flat_map(|(word, gap)| [word, gap]);
    format!(
        "{}{}{}",
        &old[..front],
        text.collect::<String>(),
        &old[back..]
    )
}

/// Where each word of a text is in another one that was made of it.
fn places(was: &[&str], now: &[&str]) -> Vec<Option<usize>> {
    let front = was.iter().zip(now).take_while(|(a, b)| a == b).count();
    let back = was[front..].iter().rev().zip(now[front..].iter().rev());
    let back = back.take_while(|(a, b)| a == b).count();
    let [ends, after] = [was.len(), now.len()].map(|all| all - back);
    let between = same_words(&was[front..ends], &now[front..after]);
    let between = between.into_iter().map(|place| Some(front + place?));
    let front = (0..front).map(Some);
    front
        .chain(between)
        .chain((after..now.len()).map(Some))
        .collect()
}

/// The same between the first and the last difference: the most that can have stayed in its order.
/// Nothing is the same if most words are new and some of the old ones went, or if there are too
/// many to find out.
fn same_words(was: &[&str], now: &[&str]) -> Vec<Option<usize>> {
    if was.len() == now.len() && was.iter().zip(now).all(|(a, b)| alike(a, b) > 0) {
        return (0..now.len()).map(Some).collect();
    }
    let mut out = vec![None; was.len()];
    let width = now.len() + 1;
    if (was.len() + 1) * width > 1_000_000 {
        return out;
    }
    // What the words from two places on have in common.
    let mut common = vec![0; (was.len() + 1) * width];
    for (i, a) in was.iter().enumerate().rev() {
        for (j, b) in now.iter().enumerate().rev() {
            let at = i * width + j;
            let other = common[at + 1].max(common[at + width]);
            common[at] = match alike(a, b) {
                0 => other,
                some => other.max(some + common[at + width + 1]),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < was.len() && j < now.len() {
        let at = i * width + j;
        let some = alike(was[i], now[j]);
        if some > 0 && common[at] == some + common[at + width + 1] {
            out[i] = Some(j);
            (i, j) = (i + 1, j + 1);
        } else if common[at] == common[at + width] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let stayed = out.iter().flatten().count();
    if stayed * 2 < now.len() && stayed < was.len() {
        return vec![None; was.len()];
    }
    // As many others between two of them are those that were there, written differently.
    let mut next = (0, 0);
    for i in 0..=was.len() {
        let place = out.get(i).copied().unwrap_or(Some(now.len()));
        let Some(j) = place else { continue };
        if i - next.0 == j - next.1 {
            for (place, j) in out[next.0..i].iter_mut().zip(next.1..) {
                *place = Some(j);
            }
        }
        next = (i + 1, j + 1);
    }
    out
}

/// The words of a text, and what is between them. It may begin or end with an empty one.
fn words(text: &str) -> (Vec<&str>, Vec<&str>) {
    let (mut words, mut gaps) = (Vec::new(), Vec::new());
    let mut rest = text;
    loop {
        let (word, more) = rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len()));
        words.push(word);
        if more.is_empty() {
            return (words, gaps);
        }
        let end = more.find(|c: char| !c.is_whitespace());
        let (gap, more) = more.split_at(end.unwrap_or(more.len()));
        gaps.push(gap);
        rest = more;
    }
}

/// 3 for the same word, 2 for one with a correction, which leaves at least half of it at its
/// beginning and at its end, and 0 for another.
fn alike(a: &str, b: &str) -> u32 {
    if a == b {
        return 3;
    }
    let [m, n] = [a, b].map(|word| word.chars().count());
    let (long, short) = (m.max(n), m.min(n));
    if short * 2 < long {
        return 0;
    }
    let front = a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    let back = a.chars().rev().zip(b.chars().rev()).take(short - front);
    let back = back.take_while(|(a, b)| a == b).count();
    if (front + back) * 2 >= long { 2 } else { 0 }
}

/// The cells of a text from a spreadsheet. One in quotation marks can hold tabs and lines.
fn rows(text: &str) -> Vec<Vec<String>> {
    let ends = ["\r\n", "\n", "\r"];
    let mut rest = (ends.iter())
        .find_map(|end| text.strip_suffix(end))
        .unwrap_or(text);
    let mut out = vec![Vec::new()];
    loop {
        let (cell, after) = quoted(rest).unwrap_or_else(|| {
            let end = rest.find(['\t', '\n', '\r']).unwrap_or(rest.len());
            (rest[..end].to_owned(), &rest[end..])
        });
        if let Some(row) = out.last_mut() {
            row.push(cell);
        }
        let next = after.strip_prefix("\r\n").or(after.get(1..));
        let Some(next) = next else {
            return out;
        };
        if !after.starts_with('\t') {
            out.push(Vec::new());
        }
        rest = next;
    }
}

/// A cell that begins and ends with a quotation mark, and what comes after it.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut rest = text.strip_prefix('"')?;
    let mut cell = String::new();
    loop {
        let end = rest.find('"')?;
        cell += &rest[..end];
        rest = &rest[end + 1..];
        match rest.strip_prefix('"') {
            Some(more) => {
                cell.push('"');
                rest = more;
            }
            None if rest.is_empty() || rest.starts_with(['\t', '\n', '\r']) => {
                return Some((cell, rest));
            }
            None => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GROUPS;
    use crate::set::{Entry, variable};

    /// Specimens a, b, c and so on with one variable.
    fn set(column: &[&str]) -> Set {
        let mut set = Set::new("s", 0, 2);
        let filled: Vec<_> = (column.iter())
            .map(|v| Some(*v).filter(|v| !v.is_empty()))
            .collect();
        let (sex, values) = variable("sex", &filled);
        set.variables.push(sex);
        for (value, name) in values.into_iter().zip('a'..) {
            let mut entry = Entry::new(name);
            entry.values.push(value);
            set.entries.push(entry);
        }
        set.finish()
    }

    fn column(set: &Set, variable: usize) -> Vec<&str> {
        let all = 0..set.entries.len();
        all.map(|e| set.text(e, Field::Value(variable))).collect()
    }

    fn write(entry: usize, field: Field, text: &str) -> Change {
        Change::fill(text, &[entry], &[field])
    }

    /// Everything that a change can touch.
    #[derive(Debug, PartialEq)]
    struct Seen {
        variables: Vec<Variable>,
        words: Vec<[String; 2]>,
        values: Vec<Vec<Option<usize>>>,
    }

    fn seen(set: &Set) -> Seen {
        let entries = || set.entries.iter();
        Seen {
            variables: set.variables.clone(),
            words: entries()
                .map(|e| [e.name.clone(), e.note.clone()])
                .collect(),
            values: entries().map(|e| e.values.clone()).collect(),
        }
    }

    const SEX: Field = Field::Value(0);

    #[test]
    fn a_value_keeps_its_colour_while_others_change() {
        let mut set = set(&["f", "f", "f", "m", "m", "x"]);
        let mut ledger = Ledger::default();
        assert_eq!(set.variables[0].values, ["f", "m", "x"]);
        // Now there are more of the second, and none of the third.
        let more = Change::fill(" m ", &[1, 2, 5], &[SEX]);
        let done = ledger.change(&mut set, more).unwrap().unwrap();
        assert_eq!(
            (done.entry, done.field, done.cells),
            (Some(1), Some(SEX), 3)
        );
        assert_eq!(set.variables[0].values, ["f", "m"]);
        assert_eq!(set.counted(0), [("m", 5), ("f", 1)]);

        // One that takes the place of another takes its colour as well.
        ledger.change(&mut set, write(0, SEX, "female")).unwrap();
        assert_eq!(set.variables[0].values, ["female", "m"]);
        ledger.change(&mut set, write(0, SEX, "")).unwrap();
        assert_eq!(set.variables[0].values, ["", "m"]);
        assert_eq!(set.counted(0), [("m", 5)]);
        let groups = set.by_value(Some(0));
        let groups: Vec<_> = groups.iter().map(|g| (g.name.as_str(), g.sign)).collect();
        assert_eq!(groups, [("m", Some(1)), ("값 없음", None)]);
        assert_eq!(set.groupings(), [] as [usize; 0]);

        for expected in ["female", "f", "f"] {
            assert_eq!(ledger.next(false), Some(set.id));
            ledger.back(&mut set, false).unwrap().unwrap();
            assert_eq!(set.text(0, SEX), expected);
        }
        assert_eq!(set.variables[0].values, ["f", "m", "x"]);
        assert_eq!(column(&set, 0), ["f", "f", "f", "m", "m", "x"]);
        assert_eq!(ledger.back(&mut set, false).unwrap(), None);
    }

    #[test]
    fn groups_beyond_the_signs_stay_together_after_a_change() {
        let all = ["1", "1", "2", "2", "3", "3", "4", "4", "5", "5", "6", "6"];
        let all = [&all[..], &["7", "7", "8", "8", ""]].concat();
        let mut set = set(&all);
        let mut ledger = Ledger::default();
        assert_eq!(set.legend(Some(0)).len(), GROUPS + 1);
        // One of the first is gone, and nobody moves up to its colour.
        ledger
            .change(&mut set, Change::fill("1", &[2, 3], &[SEX]))
            .unwrap();
        let legend = set.legend(Some(0));
        let signs: Vec<_> = legend.iter().map(|g| g.sign).collect();
        assert_eq!(signs, [Some(0), Some(2), Some(3), Some(4), Some(5), None]);
        assert_eq!(legend[5].name, "그 밖");
        assert_eq!(legend[5].members, [12, 13, 14, 15, 16]);
        assert_eq!(legend.iter().map(|g| g.members.len()).sum::<usize>(), 17);
    }

    #[test]
    fn variables_come_and_go_with_their_values() {
        let mut set = set(&["f", "m", "", "f"]);
        let mut ledger = Ledger::default();
        let mut change = |set: &mut Set, c| ledger.change(set, c);
        let done = change(&mut set, Change::Add(" 종 ".into()))
            .unwrap()
            .unwrap();
        assert_eq!(
            (done.field, done.places),
            (Some(Field::Value(1)), vec![Some(0)])
        );
        assert_eq!(
            (set.variables[1].name.as_str(), set.variables[1].taxon),
            ("종", true)
        );
        assert_eq!(column(&set, 1), ["", "", "", ""]);
        change(&mut set, write(3, Field::Value(1), "alata")).unwrap();
        change(&mut set, Change::Add("place".into())).unwrap();

        for (name, why) in [("sex", "같은 이름"), ("  ", "이름이 있어야")] {
            let variable = 2;
            let name = name.to_owned();
            let rename = Change::Rename {
                variable,
                name: name.clone(),
            };
            assert!(change(&mut set, rename).unwrap_err().contains(why));
            assert!(
                change(&mut set, Change::Add(name))
                    .unwrap_err()
                    .contains(why)
            );
        }
        let same = Change::Rename {
            variable: 0,
            name: " sex".into(),
        };
        assert_eq!(change(&mut set, same).unwrap(), None);
        assert!(change(&mut set, Change::Remove(3)).is_err());
        assert!(change(&mut set, write(4, SEX, "f")).is_err());
        assert!(change(&mut set, write(0, Field::Value(3), "f")).is_err());

        let moved = change(&mut set, Change::Move { variable: 0, to: 2 })
            .unwrap()
            .unwrap();
        assert_eq!(moved.places, [Some(2), Some(0), Some(1)]);
        assert_eq!(column(&set, 2), ["f", "m", "", "f"]);
        assert_eq!(column(&set, 0), ["", "", "", "alata"]);
        let gone = change(&mut set, Change::Remove(0)).unwrap().unwrap();
        assert_eq!(
            (gone.field, gone.places),
            (None, vec![None, Some(0), Some(1)])
        );
        assert_eq!(column(&set, 1), ["f", "m", "", "f"]);

        let back = ledger.back(&mut set, false).unwrap().unwrap();
        assert_eq!(back.places, [Some(1), Some(2)]);
        assert_eq!(back.field, Some(Field::Value(0)));
        assert_eq!(column(&set, 0), ["", "", "", "alata"]);
        let back = ledger.back(&mut set, false).unwrap().unwrap();
        assert_eq!(back.places, [Some(1), Some(2), Some(0)]);
        assert_eq!(column(&set, 0), ["f", "m", "", "f"]);
    }

    #[test]
    fn a_specimen_keeps_its_name() {
        let mut set = set(&["f", "m"]);
        set.entries[1].note = "first line\r\n second".into();
        let mut ledger = Ledger::default();
        let why = ledger
            .change(&mut set, write(0, Field::Name, " "))
            .unwrap_err();
        assert!(why.contains("이름이 있어야"));
        // A field with one line shows it like this.
        let same = write(1, Field::Note, "first line second");
        assert_eq!(ledger.change(&mut set, same).unwrap(), None);
        assert_eq!(set.entries[1].note, "first line\r\n second");

        let all = [Field::Name, SEX, Field::Note];
        ledger
            .change(&mut set, Change::clear(&[0, 1], &all))
            .unwrap();
        assert_eq!(set.copied(&[0, 1], &all), "a\t\t\nb\t\t");
        ledger.change(&mut set, write(0, Field::Name, "z")).unwrap();
        ledger.back(&mut set, false).unwrap().unwrap();
        ledger.back(&mut set, false).unwrap().unwrap();
        assert_eq!(set.copied(&[0], &all), "a\tf\t");
        assert_eq!(set.entries[1].note, "first line\r\n second");
    }

    /// The user sees a note in one line and changes something in it.
    #[test]
    fn what_a_cell_shows_is_no_change_of_it() {
        for note in [
            "",
            "one line",
            " left\r\n\r\n\tright \n",
            "a\nb\tc",
            "\n \n",
        ] {
            let mut set = set(&["f"]);
            set.entries[0].note = note.to_owned();
            let line = set.line(0, Field::Note).into_owned();
            assert_eq!(line, clean(note));
            assert!(!line.contains(['\t', '\n', '\r']), "{line:?}");
            let done = Ledger::default().change(&mut set, write(0, Field::Note, &line));
            assert_eq!(done, Ok(None));
            assert_eq!(set.text(0, Field::Note), note);
        }
    }

    #[test]
    fn a_note_keeps_the_lines_that_nobody_has_touched() {
        let old = " first line\r\nsecnd line\n\n  third ";
        for (new, expected) in [
            // A letter in the second line.
            (
                "first line second line third",
                " first line\r\nsecond line\n\n  third ",
            ),
            (
                "First line secnd line third",
                "First line\r\nsecnd line\n\n  third ",
            ),
            (
                "first line secnd line third, more",
                " first line\r\nsecnd line\n\n  third, more",
            ),
            // Two lines become one, and a line goes.
            (
                "first linesecnd line third",
                " first linesecnd line\n\n  third ",
            ),
            ("first line third", " first line\r\nthird "),
            ("secnd line third", "secnd line\n\n  third "),
            ("first line", " first line"),
            ("", ""),
            ("other", "other"),
            ("  other\tnote ", "other note"),
            // With lines of its own.
            ("first line\nthird", "first line\nthird"),
            // The same in the lines of another system.
            (" first line\nsecnd line\n\n  third ", old),
            ("first line secnd line third", old),
        ] {
            assert_eq!(noted(old, new), expected, "{new:?}");
        }
        assert_eq!(noted("a b", "a\nb"), "a\nb");
        assert_eq!(noted("a\nb\nc", "a b\nc"), "a b\nc");
        assert_eq!(noted("aaa", "aa"), "aa");
        assert_eq!(noted("aa", "aaaa"), "aaaa");

        // Whatever is written, the user sees it afterwards, except for how wide a gap is.
        let mut random = crate::set::tests::random(5);
        let mut text = |parts: &[&str]| {
            let n = random(9);
            (0..n)
                .map(|_| parts[random(parts.len())])
                .collect::<String>()
        };
        let words = |text: &str| -> Vec<String> {
            clean(text).split_whitespace().map(str::to_owned).collect()
        };
        for _ in 0..5000 {
            let old = text(&["a", "b", "가", " ", "\n", "\r\n", "\t", "  ", "\u{a0}"]);
            let new = text(&["a", "b", "가", " ", "\n", "  "]);
            let now = noted(&old, &new);
            assert_eq!(words(&now), words(&new), "{old:?} and {new:?}");
        }
    }

    #[test]
    fn a_pasted_note_keeps_its_lines() {
        let mut set = set(&["f", "m"]);
        let mut ledger = Ledger::default();
        set.entries[0].note = "a\r\n\"b\"\r\nc".into();
        let all = [Field::Name, Field::Note];
        let text = set.copied(&[0], &all);
        ledger.change(&mut set, Change::clear(&[0], &all)).unwrap();
        assert_eq!(set.text(0, Field::Note), "");
        let (change, _) = Change::paste(&format!("{text}\r\n"), &[0, 1], &all, [1, 1]);
        ledger.change(&mut set, change).unwrap();
        assert_eq!(set.text(0, Field::Note), "a\r\n\"b\"\r\nc");
        // Other cells have only one line.
        let (change, _) = Change::paste("\"a\nb\"\t\"c\nd\"", &[1], &[Field::Name, SEX], [1, 1]);
        ledger.change(&mut set, change).unwrap();
        assert_eq!((set.text(1, Field::Name), set.text(1, SEX)), ("a b", "c d"));
        ledger.back(&mut set, false).unwrap().unwrap();
        ledger.back(&mut set, false).unwrap().unwrap();
        ledger.back(&mut set, false).unwrap().unwrap();
        assert_eq!(set.text(0, Field::Note), "a\r\n\"b\"\r\nc");
    }

    /// The index of a value may stay the same although the value does not.
    #[test]
    fn what_was_written_goes_by_the_texts() {
        let mut set = set(&["f", "m", "m"]);
        let step = set.step(write(0, SEX, "x")).unwrap().unwrap();
        let before = set.entries[0].values.clone();
        let (back, _) = set.take(step);
        assert_eq!(set.entries[0].values, before);
        let edit = set.edit(&back);
        let key = set.variables[0].key;
        assert_eq!(edit.values, [(0, key, "x".to_owned())]);
        assert!(edit.variables.is_none() && edit.words.is_empty());

        let (back, _) = set.take(Step::Remove(0));
        assert_eq!(set.edit(&back).variables, Some(Vec::new()));
        let (back, _) = set.take(back);
        let edit = set.edit(&back);
        assert_eq!(edit.variables, Some(vec![(key, "sex".to_owned())]));
        assert_eq!(edit.values.len(), 3);
    }

    #[test]
    fn cells_go_to_a_spreadsheet_and_back() {
        let paste = |text: &str, chosen| {
            let fields = [Field::Name, SEX, Field::Note];
            let (change, lost) = Change::paste(text, &[2, 0, 1], &fields, chosen);
            let Change::Paste(cells) = change else {
                unreachable!()
            };
            let cells = cells.into_iter().map(|c| (c.entry, c.field, c.text));
            (cells.collect::<Vec<_>>(), lost)
        };
        let cell = |entry, field, text: &str| (entry, field, text.to_owned());
        // The rows as they are shown, and nothing beyond them.
        let (cells, lost) = paste("x\tf\r\ny\tm\r\n", [1, 1]);
        let expected = [
            cell(2, Field::Name, "x"),
            cell(2, SEX, "f"),
            cell(0, Field::Name, "y"),
            cell(0, SEX, "m"),
        ];
        assert_eq!((&cells[..], lost), (&expected[..], 0));
        let (cells, lost) = paste("1\t2\t3\t4\n\n\n5\t6\n", [1, 1]);
        assert_eq!((cells.len(), lost), (5, 3));
        // A single one goes everywhere that is chosen.
        let (cells, lost) = paste("f\n", [2, 2]);
        assert_eq!((cells.len(), lost), (4, 0));
        assert!(cells.iter().all(|c| c.2 == "f"));
        assert_eq!(paste("f", [9, 9]).0.len(), 9);
        assert_eq!(paste("", [1, 1]).0, [cell(2, Field::Name, "")]);
        assert_eq!(Change::paste("a\tb", &[], &[], [1, 1]).1, 2);

        let mut set = set(&["f", "\"m\" or so", ""]);
        set.entries[2].note = "two\nlines\twith a \"tab\"".into();
        let (all, fields) = ([0, 1, 2], [SEX, Field::Note]);
        let text = set.copied(&all, &fields);
        let last = "\t\"two\nlines\twith a \"\"tab\"\"\"";
        assert_eq!(text, format!("f\t\n\"\"\"m\"\" or so\"\t\n{last}"));
        let (change, lost) = Change::paste(&text, &all, &fields, [1, 1]);
        assert_eq!(lost, 0);
        assert_eq!(Ledger::default().change(&mut set, change).unwrap(), None);
        // Marks that belong to the text.
        assert_eq!(rows("\"a\" b\t\"c"), [["\"a\" b", "\"c"]]);
        assert_eq!(rows("\"a\"\"b\"\n\"\""), [["a\"b"], [""]]);
    }

    #[test]
    fn empty_cells_at_the_end_are_copied_as_well() {
        let set = set(&["f", "", "m", "m"]);
        let copied = |entries: &[usize]| set.copied(entries, &[SEX]);
        for (entries, text) in [
            (&[0][..], "f"),
            (&[0, 1], "f\n\n"),
            (&[1, 0], "\nf"),
            // An empty text would be no text for the clipboard.
            (&[1], "\n"),
            (&[], ""),
        ] {
            assert_eq!(copied(entries), text);
        }
        let cell = |entry, text: &str| Cell {
            entry,
            field: SEX,
            text: text.to_owned(),
        };
        for chosen in [[1, 1], [2, 1]] {
            let pasted = Change::paste(&copied(&[0, 1]), &[2, 3], &[SEX], chosen);
            let expected = Change::Paste(vec![cell(2, "f"), cell(3, "")]);
            assert_eq!(pasted, (expected, 0));
        }
        let (pasted, _) = Change::paste(&copied(&[1]), &[2, 3], &[SEX], [2, 1]);
        assert_eq!(pasted, Change::Paste(vec![cell(2, ""), cell(3, "")]));
    }

    #[test]
    fn everything_can_be_taken_back_and_done_again() {
        let mut sets = [set(&["f", "f", "m", "x", "", "y", "y"]), set(&["1", "2"])];
        let mut ledger = Ledger::default();
        let mut states = vec![sets.each_ref().map(seen)];
        let mut random = crate::set::tests::random(7);
        let words = ["f", "m", "x", "y", "z", "w", "", " f"];
        while states.len() < 150 {
            let set = &mut sets[random(2)];
            let (n, v) = (set.entries.len(), set.variables.len());
            let change = match random(12) {
                0 => Change::Add(format!("v{}", random(9))),
                1 if v > 0 => Change::Remove(random(v)),
                2 if v > 0 => Change::Move {
                    variable: random(v),
                    to: random(v),
                },
                3 if v > 0 => Change::Rename {
                    variable: random(v),
                    name: format!("v{}", random(9)),
                },
                _ => Change::Write(
                    (0..1 + random(5))
                        .map(|_| Cell {
                            entry: random(n),
                            field: match random(v + 2) {
                                0 => Field::Name,
                                1 => Field::Note,
                                k => Field::Value(k - 2),
                            },
                            text: words[random(words.len())].to_owned(),
                        })
                        .collect(),
                ),
            };
            let before = seen(set);
            let names: Vec<String> = set.variables.iter().map(|v| v.name.clone()).collect();
            let renames = matches!(change, Change::Rename { .. });
            match ledger.change(set, change) {
                Ok(Some(done)) => {
                    assert_eq!(done.set, set.id);
                    for (name, place) in names.iter().zip(&done.places) {
                        let now = place.map(|p| &set.variables[p].name);
                        assert!(renames || now.is_none_or(|now| now == name));
                    }
                    states.push(sets.each_ref().map(seen));
                }
                Ok(None) | Err(_) => assert_eq!(seen(set), before),
            }
            for set in &sets {
                for v in &set.variables {
                    let used: HashSet<_> = v.used().map(|u| u.1).collect();
                    assert_eq!(used.len(), v.used().count());
                    assert!(v.values.last().is_none_or(|v| !v.is_empty()));
                }
                let whole = |e: &Entry| e.values.len() == set.variables.len();
                assert!(set.entries.iter().all(whole));
                for v in 0..set.variables.len() {
                    let members = |g: Vec<crate::Group>| g.iter().map(|g| g.members.len()).sum();
                    let count: usize = members(set.by_value(Some(v)));
                    assert_eq!(count, set.entries.len());
                    assert!(set.counted(v).iter().all(|c| c.1 > 0));
                }
            }
        }
        for _ in 0..2 {
            for again in [false, true] {
                for step in 1..states.len() {
                    let id = ledger.next(again).unwrap();
                    let set = sets.iter_mut().find(|s| s.id == id).unwrap();
                    ledger.back(set, again).unwrap().unwrap();
                    let expected = if again { step } else { states.len() - 1 - step };
                    assert!(sets.each_ref().map(seen) == states[expected]);
                }
                assert_eq!(ledger.next(again), None);
            }
        }
        ledger.retain(|id| id == sets[1].id);
        assert_eq!(ledger.next(false), Some(sets[1].id));
        assert_eq!(ledger.back(&mut sets[0], false).unwrap(), None);
    }

    /// A text from the clipboard takes the place of the whole note.
    #[test]
    fn a_pasted_note_is_the_one_that_was_copied() {
        let mut ledger = Ledger::default();
        for (new, old) in [
            ("a\nb c", "a b\nc"),
            ("영월\n채집 2019", "영월 채집\n2019"),
            ("A\nB\nC D", "A\nB C\nD"),
            ("one two\nthree", "one\ntwo\nthree"),
            ("one two three", "one\ntwo three four"),
            ("one", "p\nq"),
            ("a\tb", "a b"),
            // Cut and put back.
            ("a\tb", ""),
            (" room \n", ""),
            (" room ", ""),
            ("첫 줄\r\n둘째 줄\r\n\r\n  끝", ""),
        ] {
            let mut set = set(&["f", "m"]);
            set.entries[0].note = new.into();
            set.entries[1].note = old.into();
            let text = set.copied(&[0], &[Field::Note]);
            let (change, _) = Change::paste(&text, &[1], &[Field::Note], [1, 1]);
            ledger.change(&mut set, change).unwrap().unwrap();
            assert_eq!(set.text(1, Field::Note), new, "over {old:?}");
            ledger.back(&mut set, false).unwrap().unwrap();
            assert_eq!(set.text(1, Field::Note), old);
        }
        // What nobody would see is no change: other ends of the lines, and lines that a program
        // has made one of.
        for (new, old) in [("a\nb", "a\r\nb"), ("a b", "a\r\nb"), ("a b ", "a b")] {
            let mut set = set(&["f"]);
            set.entries[0].note = old.into();
            let text = format!("\"{new}\"");
            let (change, _) = Change::paste(&text, &[0], &[Field::Note], [1, 1]);
            assert_eq!(ledger.change(&mut set, change).unwrap(), None);
            assert_eq!(set.text(0, Field::Note), old);
        }
    }

    #[test]
    fn a_note_can_be_changed_in_several_places() {
        let old = "Locality: Yeongwol\nBed 3\nCollected 1998\r\n\r\nLeg. Kim";
        for (new, expected) in [
            (
                "Locality: Yeongwoll Bed 3 Collected 1998 Leg. Kimm",
                "Locality: Yeongwoll\nBed 3\nCollected 1998\r\n\r\nLeg. Kimm",
            ),
            // Also right beside the ends of lines, with words that come and go.
            (
                "Loc.: Yeongwol Bed 4 collected in 1999 Leg. Kim, Lee",
                "Loc.: Yeongwol\nBed 4\ncollected in 1999\r\n\r\nLeg. Kim, Lee",
            ),
            (
                "Site: Yeongwol 3 Collected 1998 Kim?",
                "Site: Yeongwol\n3\nCollected 1998\r\n\r\nKim?",
            ),
            // Several lines go, and something comes into another one.
            // Joined across the end of a line.
            (
                "Locality: Yeongwol Bed Collected 199Leg. Kimm",
                "Locality: Yeongwol\nBed\nCollected 199Leg. Kimm",
            ),
            ("Yeongwol (Bed) 3 Kim", "Yeongwol\n(Bed) 3\nKim"),
            // Something else altogether, with a word that was there as well.
            ("One 3 two four five six.", "One 3 two four five six."),
        ] {
            assert_eq!(noted(old, new), expected, "{new:?}");
        }
        assert_eq!(noted("Yeongwol\nKim", "Yeongwoll Kimm"), "Yeongwoll\nKimm");
        assert_eq!(noted("found\nhere", "other note"), "other note");
        // The last word of a line goes, and the first one.
        assert_eq!(noted("a b\nc d", "a c d"), "a\nc d");
        assert_eq!(noted("a b\nc d", "a b d"), "a b\nd");
        assert_eq!(noted("a b\nc d", "a b x d"), "a b\nx d");
        assert_eq!(
            noted("a b\nc", "x a many words b c, too"),
            "x a many words b\nc, too"
        );

        // Whatever words are written differently, the lines stay.
        let mut random = crate::set::tests::random(3);
        for _ in 0..2000 {
            let count = 2 + random(12);
            let (mut old, mut new, mut expected) = (String::new(), String::new(), String::new());
            for i in 0..count {
                let gap = ["", " ", "\n", "\r\n", "\n\n "][if i == 0 { 0 } else { 1 + random(4) }];
                let word = format!("word{i}");
                let now = match random(3) {
                    0 => format!("Word{i}"),
                    1 => format!("word{i}x"),
                    _ => word.clone(),
                };
                old += &format!("{gap}{word}");
                expected += &format!("{gap}{now}");
                new += &format!("{}{now}", if i == 0 { "" } else { " " });
            }
            assert_eq!(noted(&old, &new), expected, "{old:?} and {new:?}");
        }
        // One place is written differently, wherever it is: no line ends elsewhere because of that.
        for _ in 0..20_000 {
            let mut old = String::new();
            for i in 0..4 + random(6) {
                let gap = ["\n", " "][random(2)];
                old += if i == 0 { "" } else { gap };
                old += ["be", "lo", "x"][random(3)];
                old += &i.to_string();
                old += ["d", "cus", ""][random(3)];
            }
            let from = random(old.len());
            let to = (from + random(5)).min(old.len());
            let written = ["", "x", "Be", "9", "q r"][random(5)];
            let expected = [&old[..from], written, &old[to..]].concat();
            let new = expected.replace('\n', " ");
            if new != clean(&new) || new.contains("  ") {
                continue;
            }
            let now = noted(&old, &new);
            assert_eq!(clean(&now), new);
            let stays = |(a, b): (char, char)| a != '\n' || b == '\n';
            let stay = expected.chars().zip(now.chars()).all(stays);
            assert!(stay, "{old:?} and {new:?}: {now:?}");
        }
        // A book is not compared word by word, but it can be changed.
        let long = "word\n".repeat(100_000);
        let new = format!("x {} y", "word ".repeat(100_000).trim());
        assert!(noted(&long, &new).starts_with("x word"));
    }
}
