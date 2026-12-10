//! Contract for the `fact_notes` domain concept.

use super::types::{Naming, Note};
use crate::domain::module_tree::types::{ModuleFacts, ModuleSegment};

/// Operations provided by the `fact_notes` domain concept.
pub(crate) trait FactNotes {
    /// The facts of a file as notes.
    #[cfg(test)]
    fn note_of<'a>(&self, facts: &'a ModuleFacts) -> Note<'a>;

    /// The facts a note holds, with the paths written that start with a name `names` does not hold left out: a path that starts with
    /// a name no module of the repository bears, and no `crate`, `self` or `super`, names nothing of it.
    fn facts_of(&self, note: &Note<'_>, names: &impl Fn(&ModuleSegment) -> Naming) -> ModuleFacts;
}
