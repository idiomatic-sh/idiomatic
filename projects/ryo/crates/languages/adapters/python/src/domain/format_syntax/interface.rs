//! The `format_syntax` concept's interface.
use super::types::PercentOutcome;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{Dictionary, FormatFieldRow, FormatParseRow, Rows};

/// Project the grammar into the requested rows on demand.
pub(crate) trait FormatSyntaxServicePort {
    /// Node coordinates shared with the traversing reader.
    type Nodes: NodeServicePort;

    /// Stream all `FormatParse` rows.
    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<FormatParseRow>,
    );
    /// Stream all `FormatField` rows.
    fn field_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<FormatFieldRow>,
    );
}
