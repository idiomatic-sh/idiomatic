//! What the language's conformance is held to besides the files of its fixtures: how each kind of its trees is shown and the typed rows
//! each fixture must give. TOML has no project, so it gives no rows of one.

pub(crate) mod contract;
pub(crate) mod contracts;
pub(crate) mod kinds;
#[cfg(test)]
pub(crate) mod reading;
#[cfg(not(bless))]
mod relations;

use self::contract::{Expected, Fixtures, Shape, Unfilled};
use crate::outbound::syntax::fixtures::library;

/// The fixtures of the language.
#[must_use = "returns the full fixture set used by crate unit tests"]
pub(crate) fn expected() -> Fixtures {
    Fixtures {
        kinds: kinds::shown(),
        relations: stated_relations(),
        shape: Some(Shape::Walk(library::walk())),
        oracle: Some(library::oracle()),
        unfilled: stated_unfilled(),
    }
}

/// The rows each relation read from trees is held to.
#[cfg(not(bless))]
pub(crate) fn stated_relations() -> Vec<Expected> {
    relations::expected()
}

/// The rows each relation read from trees is held to: none while they are written (`--bless`).
#[cfg(bless)]
pub(crate) fn stated_relations() -> Vec<Expected> {
    Vec::new()
}

/// The columns of the relations the language reads that its fixtures cannot show filled, each with why it never applies.
#[cfg(not(bless))]
fn stated_unfilled() -> Vec<Unfilled> {
    relations::unfilled()
}

/// The columns its fixtures cannot show filled: none while the rows are written (`--bless`), which holds no column.
#[cfg(bless)]
fn stated_unfilled() -> Vec<Unfilled> {
    Vec::new()
}
