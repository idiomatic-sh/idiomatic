//! The `key_facts` concept's interface.

use super::types::KeyBuild;
use crate::domain::model::types::KeyTableState;
use crate::domain::node::types::SyntaxFile;

/// The `key_facts` concept interface.
pub(crate) trait KeyFactsServicePort {
    /// Finds the class of every constant of `file`, by node id: one pass from the last node to the first, so an element's class is
    /// known before its tuple's is asked. A class is named by its last member in the file.
    /// Returns whether storage was sufficient for the whole file.
    #[must_use = "withhold constant classes when the key table is partial"]
    fn keyed(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
    ) -> KeyTableState;
}
