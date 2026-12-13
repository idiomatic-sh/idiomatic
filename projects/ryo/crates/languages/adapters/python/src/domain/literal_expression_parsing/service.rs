//! Reconstruct preserved logical string carriers and cache only syntactic outcomes.

/// Stable replay identifier retained when the writer moved into the service.
const POINT_PARSE_ROWS: &str = concat!(
    module_path!(),
    stringify!(::),
    stringify!(LiteralParseWriter.parse_rows)
);

use super::constants;
use super::interface::LiteralExpressionParsing;
use super::types::{LiteralAnswer, LiteralParseOutcome};
use crate::domain::model_names::interface::ModelNames;
use crate::domain::node_projection::interface::NodeRows;
use crate::domain::node_projection::types::RowProjection;

use crate::domain::model_names::types::FixedWords;
use crate::domain::node_projection::types::SyntaxFile;
use ryo_language::NameText;

/// Missing logical carriers must remain observable through a partial relation read.
pub(crate) const INCOMPLETE: &str = constants::INCOMPLETE;

/// The `literal_expression_parsing` concept's implementation.
#[derive(Clone, Debug)]
pub(crate) struct LiteralExpressionParsingService<I, N, W> {
    /// Row policies selected at the provider root.
    projection: RowProjection<N, W>,
    /// Recording kit selected at provider construction.
    instruments: I,
}

impl<I: ryo_language::Instruments, N, W> LiteralExpressionParsingService<I, N, W> {
    /// Bind row projection and instrumentation once for all files.
    pub(crate) const fn new(projection: RowProjection<N, W>, instruments: I) -> Self {
        Self {
            projection,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, N: NodeRows, W: ModelNames> LiteralExpressionParsing
    for LiteralExpressionParsingService<I, N, W>
{
    fn outcome_name(&self, outcome: LiteralParseOutcome) -> NameText<'static> {
        match outcome {
            LiteralParseOutcome::Parsed => NameText::from(constants::PARSED),
            LiteralParseOutcome::Malformed => NameText::from(constants::MALFORMED),
            LiteralParseOutcome::Unavailable => NameText::from(constants::UNAVAILABLE),
        }
    }
}

impl<I: ryo_language::Instruments, N: NodeRows, W: ModelNames>
    super::interface::WriteLiteralExpressionParsing for LiteralExpressionParsingService<I, N, W>
{
    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        outcomes: impl Iterator<Item = LiteralAnswer>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::LiteralExpressionParseRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(POINT_PARSE_ROWS));
        let mut whole =
            if syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
                ryo_language::SyntaxCompleteness::Incomplete
            } else {
                syntax.completeness.lexical
            };
        for LiteralAnswer { id, outcome } in outcomes {
            if outcome == LiteralParseOutcome::Unavailable {
                whole = ryo_language::SyntaxCompleteness::Incomplete;
            }
            rows.write(ryo_language::LiteralExpressionParseRow {
                id: self.projection.nodes.node_cell(syntax, id),
                dialect: self.projection.names.fixed_word(
                    words,
                    memo,
                    NameText::from(constants::PYTHON_STRING_ANNOTATION),
                ),
                outcome: self
                    .projection
                    .names
                    .fixed_word(words, memo, self.outcome_name(outcome)),
                file: syntax.file,
                span: self.projection.nodes.span_at(syntax, id),
            });
        }
        if whole == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(INCOMPLETE),
                ryo_language::Missing::Any,
            );
        }

        self.instruments.leave(mark, &[]);
    }
}
