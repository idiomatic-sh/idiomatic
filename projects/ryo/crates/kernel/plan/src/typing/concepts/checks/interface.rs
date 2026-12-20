//! Output heading checks.

use crate::arguments::types::ColumnNames;
use crate::lower::types::SchemaResolution;
use crate::typing::errors::TypingError;
use crate::typing::types::ArgPresence;
use crate::typing::types::ArgWord;
use crate::typing::types::ArgWords;
use crate::typing::types::ArgumentFault;
use crate::typing::types::ColumnKey;
use crate::typing::types::ColumnPresence;
use crate::typing::types::JoinSideAlias;
use crate::typing::types::KindCompat;
use crate::typing::types::OpName;
use crate::typing::types::SideColumn;
use crate::typing::types::SlotName;
use crate::typing::types::UniqueArgError;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::prepare::types::StepScope;
use ryo_relations::description::types::ColumnDescription;
use ryo_ryoql::query_syntax::types::Argument;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_syntax::types::ColumnReference;
use ryo_ryoql::query_tokens::types::QuerySpan;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;

/// Validate the emitted subject and keys against the output columns.
pub trait ChecksServicePort {
    /// Resolve a [`ColumnReference`] against single-source fields or join sides.
    ///
    /// # Errors
    /// Returns a refusal when the source alias or column is unknown or ambiguous.
    fn resolve_col_ref<'f>(
        &self,
        span: QuerySpan,
        col_ref: &ColumnReference,
        fields: &'f [ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<&'f ColumnDescription, TypingError>;
    /// Report whether two column cell kinds can be equality-joined.
    fn kinds_equal_compatible(&self, left: CellKind, right: CellKind) -> KindCompat;
    /// Refuse cross-file operations keyed on spans without a file or node column.
    ///
    /// # Errors
    /// Returns a refusal when a span key lacks the required file or node identity.
    fn check_span_only_key(
        &self,
        input_scope: StepScope,
        keys: &[ColumnDescription],
        span: QuerySpan,
    ) -> Result<(), TypingError>;
    /// Report whether any column holds `File` or `Node`.
    fn has_file_or_node(&self, fields: &[ColumnDescription]) -> ColumnPresence;
    /// Report whether any column holds `Span`.
    fn has_span(&self, fields: &[ColumnDescription]) -> ColumnPresence;
    /// Compute output scope from combined input scope and keying columns.
    fn scope_from_keys(&self, input_scope: StepScope, keys: &[ColumnDescription]) -> StepScope;
    /// Combine two step scopes (cross-file if either side is cross-file).
    fn join_scopes(&self, left: StepScope, right: StepScope) -> StepScope;
    /// Construct an open-vocabulary [`ColumnDescription`].
    fn open_col(&self, name: ArgWord, kind: CellKind) -> ColumnDescription;
    /// Extract an optional borrowed alias wrapper.
    fn alias_text<'v>(&self, alias: &'v SourceAlias) -> SchemaResolution<JoinSideAlias<'v>>;
    /// Find a column by name or return [`TypingError::UnknownColumn`].
    ///
    /// # Errors
    /// Returns a refusal when the input has no column with this name.
    fn find_column<'f>(
        &self,
        fields: &'f [ColumnDescription],
        name: ColumnKey<'_>,
        span: QuerySpan,
    ) -> Result<&'f ColumnDescription, TypingError>;
    /// Refuse adding a column whose name already exists in `fields`.
    ///
    /// # Errors
    /// Returns a refusal when the output name is already bound.
    fn ensure_new_column(
        &self,
        fields: &[ColumnDescription],
        name: ColumnKey<'_>,
        span: QuerySpan,
    ) -> Result<(), TypingError>;
    /// Check that every argument in `call` belongs to `allowed` and appears at most once.
    ///
    /// # Errors
    /// Returns a refusal when an argument is repeated.
    fn check_unique_args(
        &self,
        call: &Call,
        allowed: &[SlotName],
        error_kind: UniqueArgError,
    ) -> Result<(), TypingError>;
    /// Report whether `call` supplies an argument named `slot`.
    fn has_call_arg(&self, call: &Call, slot: SlotName) -> ArgPresence;
    /// Find the last occurrence of argument `slot` in `call` or return `BadArgument(Missing)`.
    ///
    /// # Errors
    /// Returns a refusal when the requested argument is absent.
    fn find_arg<'v>(&self, call: &'v Call, slot: SlotName) -> Result<&'v Argument, TypingError>;
    /// Extract a single text/word spelling from an [`ArgumentValue`].
    fn value_word(&self, value: &ArgumentValue) -> SchemaResolution<ArgWord>;
    /// Read a single word/text argument from `call`.
    ///
    /// # Errors
    /// Returns a refusal when the argument is absent or is not a name.
    fn arg_word(&self, call: &Call, slot: SlotName) -> Result<ArgWord, TypingError>;
    /// Read a list of word/text arguments from `call`.
    ///
    /// # Errors
    /// Returns a refusal when the argument is absent or is not a list of names.
    fn arg_words(&self, call: &Call, slot: SlotName) -> Result<ArgWords, TypingError>;
    /// Build [`TypingError::BadArgument`] for `call` and `slot`.
    fn bad_arg(&self, call: &Call, slot: SlotName, reason: ArgumentFault) -> TypingError;
    /// Build [`TypingError::BadArgument`] when the argument name is the operator name itself.
    fn bad_op_arg(&self, call: &Call, op: OpName<'_>, reason: ArgumentFault) -> TypingError;

    /// Return headings in declaration order after all referenced columns resolve.
    ///
    /// # Errors
    /// Returns a refusal when the subject or a key is missing from the output.
    fn output_headings(
        &self,
        fields: &[ColumnDescription],
        subject: &ColumnName,
        keys: &[ColumnName],
        span: QuerySpan,
    ) -> Result<ColumnNames, TypingError>;
}
