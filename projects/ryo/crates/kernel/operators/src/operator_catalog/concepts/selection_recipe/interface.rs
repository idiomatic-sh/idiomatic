//! Inspect and specialize a compiled selection for one worker.
use crate::compare::types::{AnswerBank, BoundComparison, Scalar};
use crate::operator_catalog::collections::operators::select::types::{ProjectedColumn, Selection};
use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::types::SelectArguments;
use ryo_table::table::schema::ColumnNumber;

/// Inspect and specialize a compiled selection for one worker.
pub(crate) trait SelectionRecipeServicePort {
    /// A seed lookup can supply this select directly when the only predicate is a join to
    /// the unpartitioned closure's origin and every requested output is a column.
    fn seed_projection(&self, arguments: &SelectArguments) -> Option<SeedProjection<'_>>;
    /// The prepared predicate used for native input and early-stop decisions.
    fn condition(&self) -> &Scalar;
    /// Matcher-free recipes can be shared as read-only data by the entire compatible graph.
    fn matcher(&self) -> Option<&BoundComparison>;
    /// Give only the retained worker step private 2-bit answer pages for its literal matchers.
    fn retain_answers(&mut self, bank: &mut AnswerBank);
    /// Fork the regex engines and retain the owner's exact resolved columns and literal IDs.
    fn fork(&self) -> Selection;
    /// A keyed select projects only source columns, so its requested output key
    /// can constrain its originating input without changing any predicate.
    fn mapped(&self, column: ColumnNumber) -> Option<ProjectedColumn>;
}
