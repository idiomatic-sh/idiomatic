//! Reconstruct preserved logical string carriers and cache only syntactic outcomes.
use super::constants;
use super::interface::LiteralExpressionParsingServicePort;
use super::types::{LiteralAnswer, LiteralParseOutcome};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{
    Dictionary, FileColumns, Instruments, LiteralExpressionParseRow, Missing, NameText, PointName,
    Position, ReportText, Rows, SyntaxCompleteness, TokenText, TreeLookup,
};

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

impl<Q: TreeLookup, Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    LiteralExpressionParsingService<I, N, Voc, Q>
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

impl<Q: TreeLookup, Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    LiteralExpressionParsingServicePort for LiteralExpressionParsingService<I, N, Voc, Q>
{
    type Nodes = N;
    fn decoded<'f>(&self, columns: &'f FileColumns, at: Position) -> TokenText<'f> {
        self.lookup.decoded_of(columns, at)
    }

    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = LiteralAnswer>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<LiteralExpressionParseRow>,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LiteralParseWriter.parse_rows)
        )));
        let mut whole = if syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
            SyntaxCompleteness::Incomplete
        } else {
            syntax.completeness.lexical
        };
        for LiteralAnswer { id, outcome } in outcomes {
            if outcome == LiteralParseOutcome::Unavailable {
                whole = SyntaxCompleteness::Incomplete;
            }
            rows.write(LiteralExpressionParseRow {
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
        if whole == SyntaxCompleteness::Incomplete {
            rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
        }

        self.instruments.leave(mark, &[]);
    }
}
