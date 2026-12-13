//! The `spec_facts` concept's interface.

use crate::domain::node_projection::types::SyntaxFile;
use crate::domain::spec_facts::types::{OwnedField, SpecOrdinal};
use ryo_language::Position;

/// The `spec_facts` concept interface.
pub(crate) trait SpecFacts {
    /// The f-string that holds the element at `at`: the nearest f-string above it that is no format spec; none outside one.
    #[must_use = "returns a value that should be used by the caller"]
    fn owner(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position>;

    /// Writes every interpolation of an f-string of `file` into `owned` with the f-string that holds it, the interpolations of one
    /// f-string together and in the order they are written.
    fn owned_fields(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        owned: &mut Vec<OwnedField>,
    );

    /// The place, among the interpolations `group` of one f-string, of the interpolation whose format spec holds `field`; none for
    /// an interpolation that stands in the f-string itself.
    #[must_use = "returns a value that should be used by the caller"]
    fn parent_place(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        group: &[OwnedField],
        field: OwnedField,
    ) -> Option<SpecOrdinal>;
}
