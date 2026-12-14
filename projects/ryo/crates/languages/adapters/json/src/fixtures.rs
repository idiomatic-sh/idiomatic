//! What the language's conformance is held to besides the files of its fixtures: how each kind of
//! its trees is shown and the typed rows each fixture must give.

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
#[must_use = "returns the full JSON fixture set used by crate tests"]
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

/// Unfilled column explanations declared by the fixture set.
#[cfg(not(bless))]
fn stated_unfilled() -> Vec<Unfilled> {
    relations::unfilled()
}

/// Unfilled column explanations declared while blessing.
#[cfg(bless)]
fn stated_unfilled() -> Vec<Unfilled> {
    Vec::new()
}
