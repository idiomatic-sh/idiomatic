//! Reconstruct preserved logical string carriers and cache only syntactic outcomes.
use super::constants;

use super::types::{LiteralAnswer, LiteralParseOutcome};
use crate::domain::node::interface::NodeServicePort;

use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::NameText;

/// Missing logical carriers must remain observable through a partial relation read.
pub(crate) const INCOMPLETE: &str = constants::INCOMPLETE;

/// Translate an application-owned outcome into the stable relation vocabulary.
fn outcome_name(outcome: LiteralParseOutcome) -> NameText<'static> {
    match outcome {
        LiteralParseOutcome::Parsed => NameText::from(constants::PARSED),
        LiteralParseOutcome::Malformed => NameText::from(constants::MALFORMED),
        LiteralParseOutcome::Unavailable => NameText::from(constants::UNAVAILABLE),
    }
}

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct LiteralExpressionParsingService<I, N, Voc, Q> {
    /// Resolves syntax properties on the current file.
    lookup: Q,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Syntax reader selected at composition.
    nodes: N,
}

impl<
    Q: ryo_language::TreeLookup,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    N: NodeServicePort,
> LiteralExpressionParsingService<I, N, Voc, Q>
{
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(lookup: Q, spelling: Voc, nodes: N, instruments: I) -> Self {
        Self {
            lookup,
            spelling,
            instruments,
            nodes,
        }
    }
}

impl<
    Q: ryo_language::TreeLookup,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    N: NodeServicePort,
> super::interface::LiteralExpressionParsingServicePort
    for LiteralExpressionParsingService<I, N, Voc, Q>
{
    type Nodes = N;
    fn decoded<'f>(
        &self,
        columns: &'f ryo_language::FileColumns,
        at: ryo_language::Position,
    ) -> ryo_language::TokenText<'f> {
        self.lookup.decoded_of(columns, at)
    }

    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = LiteralAnswer>,
        words: &mut ryo_language::Dictionary,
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
                dialect: self.spelling.fixed_word(
                    words,
                    memo,
                    NameText::from(constants::PYTHON_STRING_ANNOTATION),
                ),
                outcome: self.spelling.fixed_word(words, memo, outcome_name(outcome)),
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
