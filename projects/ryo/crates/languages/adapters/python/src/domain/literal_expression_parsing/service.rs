//! Reconstruct preserved logical string carriers and cache only syntactic outcomes.
use super::constants;
use super::interface::LiteralExpressionParsing;
use super::types::{LiteralAnswer, LiteralParseOutcome};
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::NodeServicePort;

use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::NameText;

/// Missing logical carriers must remain observable through a partial relation read.
pub(crate) const INCOMPLETE: &str = constants::INCOMPLETE;

/// The `literal_expression_parsing` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LiteralExpressionParsingService;

impl LiteralExpressionParsing for LiteralExpressionParsingService {
    fn outcome_name(&self, outcome: LiteralParseOutcome) -> NameText<'static> {
        match outcome {
            LiteralParseOutcome::Parsed => NameText::from(constants::PARSED),
            LiteralParseOutcome::Malformed => NameText::from(constants::MALFORMED),
            LiteralParseOutcome::Unavailable => NameText::from(constants::UNAVAILABLE),
        }
    }
}

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct LiteralParseWriter<I, N> {
    /// Worker recorder.
    pub(super) instruments: I,
    /// Syntax reader selected at composition.
    pub(super) nodes: N,
}

impl<I: ryo_language::Instruments, N: NodeServicePort>
    super::interface::LiteralExpressionParsingServicePort for LiteralParseWriter<I, N>
{
    type Nodes = N;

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
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LiteralParseWriter.parse_rows)
            )));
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
                id: self.nodes.node_cell(syntax, id),
                dialect: ModelNamesService.fixed_word(
                    words,
                    memo,
                    NameText::from(constants::PYTHON_STRING_ANNOTATION),
                ),
                outcome: ModelNamesService.fixed_word(
                    words,
                    memo,
                    LiteralExpressionParsingService.outcome_name(outcome),
                ),
                file: syntax.file,
                span: self.nodes.span_at(syntax, id),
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
