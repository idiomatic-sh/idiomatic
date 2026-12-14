//! Private typed fixtures of the TypeScript provider for unit tests.

pub(crate) mod contract;
pub(crate) mod contracts;
pub(crate) mod kinds;
#[cfg(test)]
pub(crate) mod manifest;
pub(crate) mod projects;
#[cfg(test)]
pub(crate) mod reading;
pub(crate) mod relations;
pub(crate) mod workspaces;

use contract::{Fixtures, Unfilled};
use reading::Expected;

/// The fixtures of the language for unit-test wiring.
#[must_use = "caller inspects the language fixture bundle"]
pub(crate) fn expected() -> Fixtures {
    Fixtures {
        kinds: kinds::shown(),
        relations: stated_relations(),
        manifests: Vec::new(),
        unfilled: stated_unfilled(),
    }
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

/// The columns of the relations the language reads that its fixtures cannot show filled.
#[cfg(not(bless))]
fn stated_unfilled() -> Vec<Unfilled> {
    relations::unfilled()
}

/// The columns its fixtures cannot show filled: none while the rows are written (`--bless`).
#[cfg(bless)]
fn stated_unfilled() -> Vec<Unfilled> {
    Vec::new()
}
