//! The table of a set: what is written in its cells, every change to them and to the variables,
//! and taking changes back.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use crate::Set;
use crate::set::{Variable, is_taxon};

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
    /// specimen keeps its name.
    Write(Vec<Cell>),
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

/// The changes of all sets in the order in which they were made.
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
        let Some(step) = set.step(change)? else {
            return Ok(None);
        };
        let (back, done) = set.take(step);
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
    /// one that [`Ledger::next`] names; with another one nothing happens.
    pub fn back(&mut self, set: &mut Set, again: bool) -> Option<Done> {
        let (from, to) = if again {
            (&mut self.undone, &mut self.past)
        } else {
            (&mut self.past, &mut self.undone)
        };
        let (id, step) = from.pop_if(|s| s.0 == set.id)?;
        let (back, done) = set.take(step);
        to.push((id, back));
        Some(done)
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
        let cell = |entry: &usize, field: &Field| Cell {
            entry: *entry,
            field: *field,
            text: text.to_owned(),
        };
        let row = |e| fields.iter().map(move |f| cell(e, f));
        Self::Write(entries.iter().flat_map(row).collect())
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
            return (Self::fill(only, entries, fields), 0);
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
        (Self::Write(cells), lost)
    }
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
            Change::Write(cells) => return self.written(cells),
            Change::Add(name) => {
                let name = self.free_name(&name, None)?;
                let column = Column {
                    variable: Variable {
                        taxon: is_taxon(&name),
                        name,
                        values: Vec::new(),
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

    fn written(&self, cells: Vec<Cell>) -> Result<Option<Step>, String> {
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
            let text = clean(&cell.text);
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
            match field {
                // What an import brought may hold more than one line: that is not a change.
                _ if text == clean(self.text(entry, field)) => {}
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

    fn put(&mut self, variable: usize, column: Column) {
        self.variables[variable] = column.variable;
        for (e, value) in self.entries.iter_mut().zip(column.own) {
            e.values[variable] = value;
        }
    }
}

impl Column {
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

/// The cells of a text from a spreadsheet. One in quotation marks can hold tabs and lines.
fn rows(text: &str) -> Vec<Vec<String>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut rest = text.strip_suffix('\n').unwrap_or(&text);
    let mut out = vec![Vec::new()];
    loop {
        let (cell, after) = quoted(rest).unwrap_or_else(|| {
            let end = rest.find(['\t', '\n']).unwrap_or(rest.len());
            (rest[..end].to_owned(), &rest[end..])
        });
        if let Some(row) = out.last_mut() {
            row.push(cell);
        }
        let mut after = after.chars();
        match after.next() {
            Some('\n') => out.push(Vec::new()),
            Some(_) => {}
            None => return out,
        }
        rest = after.as_str();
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
            None if rest.is_empty() || rest.starts_with(['\t', '\n']) => return Some((cell, rest)),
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
            ledger.back(&mut set, false).unwrap();
            assert_eq!(set.text(0, SEX), expected);
        }
        assert_eq!(set.variables[0].values, ["f", "m", "x"]);
        assert_eq!(column(&set, 0), ["f", "f", "f", "m", "m", "x"]);
        assert_eq!(ledger.back(&mut set, false), None);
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

        let back = ledger.back(&mut set, false).unwrap();
        assert_eq!(back.places, [Some(1), Some(2)]);
        assert_eq!(back.field, Some(Field::Value(0)));
        assert_eq!(column(&set, 0), ["", "", "", "alata"]);
        let back = ledger.back(&mut set, false).unwrap();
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
        ledger.back(&mut set, false).unwrap();
        ledger.back(&mut set, false).unwrap();
        assert_eq!(set.copied(&[0], &all), "a\tf\t");
        assert_eq!(set.entries[1].note, "first line\r\n second");
    }

    #[test]
    fn cells_go_to_a_spreadsheet_and_back() {
        let paste = |text: &str, chosen| {
            let fields = [Field::Name, SEX, Field::Note];
            let (change, lost) = Change::paste(text, &[2, 0, 1], &fields, chosen);
            let Change::Write(cells) = change else {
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
            let expected = Change::Write(vec![cell(2, "f"), cell(3, "")]);
            assert_eq!(pasted, (expected, 0));
        }
        let (pasted, _) = Change::paste(&copied(&[1]), &[2, 3], &[SEX], [2, 1]);
        assert_eq!(pasted, Change::Write(vec![cell(2, ""), cell(3, "")]));
    }

    #[test]
    fn everything_can_be_taken_back_and_done_again() {
        let mut sets = [set(&["f", "f", "m", "x", "", "y", "y"]), set(&["1", "2"])];
        let mut ledger = Ledger::default();
        let mut states = vec![sets.each_ref().map(seen)];
        let mut state = 7_u32;
        let mut random = |below: usize| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) as usize % below
        };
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
                    ledger.back(set, again).unwrap();
                    let expected = if again { step } else { states.len() - 1 - step };
                    assert!(sets.each_ref().map(seen) == states[expected]);
                }
                assert_eq!(ledger.next(again), None);
            }
        }
        ledger.retain(|id| id == sets[1].id);
        assert_eq!(ledger.next(false), Some(sets[1].id));
        assert_eq!(ledger.back(&mut sets[0], false), None);
    }
}
