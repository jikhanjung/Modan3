//! What both prototypes show: sets of specimens and their analysis, from the invented
//! trilobites or from a Modan2 library. Every number and every shape comes from here, so the
//! two windows differ only in how they draw. What the user changes in a library is saved from here
//! as well.

mod changed;
mod demo;
mod files;
mod keeper;
mod read;
mod set;
mod shelf;
mod study;
mod table;
mod view;

pub use demo::{demo, opened};
pub use files::{Model, Picture};
pub use keeper::{ELSEWHERE, ELSEWHERE_SHORT, Saving, UNSAVED, explanation};
pub use set::{
    Curve, Entry, GROUPS, Group, Landmark, Mark, Region, Set, Unit, Variable, around, fitted,
    points,
};
pub use shelf::{Kept, Opening, Outcome, Progress, Report, Shelf};
pub use study::{At, Study};
pub use table::{Cell, Change, Done, Field, Ledger};
pub use view::eye_distance;
