//! The `format_syntax` concept's interface.

use super::types::PercentOutcome;

use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;

/// Project the grammar into the requested rows on demand.
pub(crate) trait FormatSyntaxServicePort: Send + Sync + 'static {
    /// Node coordinates shared with the traversing reader.
    type Nodes: crate::domain::node::interface::NodeServicePort;

    /// Stream all `FormatParse` rows.
    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatParseRow>,
    );
    /// Stream all `FormatField` rows.
    fn field_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatFieldRow>,
    );
}
