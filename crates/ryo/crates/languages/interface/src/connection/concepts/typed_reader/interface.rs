//! Un-erased worker reader contract and its `NumberedConsumer` handle.

use super::types::NumberedFile;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::concepts::file_project::interface::FileProject;
use crate::connection::errors::WalkError;
use crate::connection::interface::FactSource;
use crate::connection::types::{FileRelation, RelationNeeds, WalkRequest};
use ryo_tree::FileTree;

/// Typed consumer receiving a walked `NumberedFile` with a concrete `FactSource`.
pub trait NumberedConsumer {
    /// Consumes one walked file and its concrete `FactSource`.
    fn consume<F>(&mut self, file: NumberedFile<'_, F>, symbols: &mut Symbols)
    where
        F: FactSource;
}

/// Un-erased worker reader opened from `NumberedWalk::open_typed`.
pub trait TypedReader {
    /// Walks one file into `tree` and passes the numbered file to `consume`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Unsupported` when the language cannot read or parse the file.
    // ignore: idiomatic.arch/no-lint-suppressions - outbound/language/api.txt mandates these 8 parameters on TypedReader::visit
    #[expect(
        clippy::too_many_arguments,
        reason = "api.txt mandates 8 parameters on NumberedReader::visit"
    )]
    fn visit(
        &mut self,
        request: WalkRequest<'_>,
        needs: RelationNeeds<'_>,
        named: &[&FileRelation],
        // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
        project: &dyn FileProject,
        tree: &mut FileTree,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError>;
}
