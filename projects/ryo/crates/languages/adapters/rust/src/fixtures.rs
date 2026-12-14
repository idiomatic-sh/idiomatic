//! What the language's conformance is held to besides the files of its fixtures: how each kind of its trees is shown and the typed rows
//! each fixture must give.

#[cfg(test)]
pub(crate) mod consulted_test;
pub(crate) mod contract;
pub(crate) mod contracts;
pub(crate) mod decode;
mod invalid_manifest;
pub(crate) mod kinds;
#[cfg(test)]
pub(crate) mod manifest;
mod packages;
mod patched;
pub(crate) mod project;
#[cfg(test)]
pub(crate) mod reading;
#[cfg(not(bless))]
mod relations;

use self::contract::{Expected, Fixtures, Shape, Unfilled};
use crate::outbound::syntax::fixtures::library;

/// The fixtures of the language.
#[must_use = "returns the full fixture set used by crate tests"]
pub(crate) fn expected() -> Fixtures {
    Fixtures {
        kinds: kinds::shown(),
        relations: stated_relations(),
        manifests: vec![
            invalid_manifest::expected(),
            packages::expected(),
            patched::expected(),
        ],
        shape: Some(Shape::Walk(library::walk())),
        oracle: Some(library::oracle()),
        unfilled: stated_unfilled(),
    }
}

/// Select by fixture folder since more than one input can exercise a catalog relation.
pub(crate) fn relation_fixture(folder: &str) -> Expected {
    #[cfg(not(bless))]
    if let Some(reference) = relations::additional(folder) {
        return reference;
    }
    stated_relations()
        .into_iter()
        .find(|reference| reference.relation == folder)
        .expect("typed reference rows for each relation")
}

/// The rows each relation read from trees is held to.
#[cfg(not(bless))]
fn stated_relations() -> Vec<Expected> {
    relations::expected()
}

/// The rows each relation read from trees is held to: none while they are written (`--bless`).
#[cfg(bless)]
fn stated_relations() -> Vec<Expected> {
    Vec::new()
}

/// Unfilled relations declared by the fixture set.
#[cfg(not(bless))]
fn stated_unfilled() -> Vec<Unfilled> {
    relations::unfilled()
}

/// Unfilled relations declared by the fixture set while blessing.
#[cfg(bless)]
fn stated_unfilled() -> Vec<Unfilled> {
    Vec::new()
}
