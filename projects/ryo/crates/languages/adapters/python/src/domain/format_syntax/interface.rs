//! The `format_syntax` concept's interface.
use super::types::PercentOutcome;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::Dictionary;
use ryo_language::FormatFieldRow;
use ryo_language::FormatParseRow;
use ryo_language::Instruments;
use ryo_language::RowsServicePort as Rows;

/// Project the grammar into the requested rows on demand.
pub(crate) trait FormatSyntaxServicePort {
    /// Node coordinates shared with the traversing reader.
    type Nodes: NodeServicePort;

    /// Recorder shared across requests.
    type Recorder: Instruments;
    /// Retain the selected kit on the projection.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind the chosen row destination for one projection.
    type Projection<'a, Out>: From<(&'a Self, &'a mut Out)> + FormatSyntaxProjectionServicePort<Out>
    where
        Self: 'a,
        Out: 'a;
}
/// Write directly to the bound destination.
pub(crate) trait FormatSyntaxProjectionServicePort<Out> {
    /// Stream all `FormatParse` rows.
    fn parse_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<FormatParseRow>;
    /// Stream all `FormatField` rows.
    fn field_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<FormatFieldRow>;
}
