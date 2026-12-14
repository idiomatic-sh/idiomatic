//! Reconstruct preserved logical string carriers and cache only syntactic outcomes.
use super::constants;
use super::interface::LiteralExpressionParsing;
use super::types::{LiteralAnswer, LiteralParseOutcome};
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;

use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::NameText;

/// Missing logical carriers must remain observable through a partial relation read.
pub(crate) const INCOMPLETE: &str = constants::INCOMPLETE;

/// The `literal_expression_parsing` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LiteralExpressionParsingService;

impl LiteralExpressionParsing for LiteralExpressionParsingService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = super::types::LiteralParseWriter<'i, I>;

    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::LiteralParseWriter { instruments }
    }

    fn outcome_name(&self, outcome: LiteralParseOutcome) -> NameText<'static> {
        match outcome {
            LiteralParseOutcome::Parsed => NameText::from(constants::PARSED),
            LiteralParseOutcome::Malformed => NameText::from(constants::MALFORMED),
            LiteralParseOutcome::Unavailable => NameText::from(constants::UNAVAILABLE),
        }
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteLiteralExpressionParsing
    for super::types::LiteralParseWriter<'_, I>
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
                id: NodeService.node_cell(syntax, id),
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
                span: NodeService.span_at(syntax, id),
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
