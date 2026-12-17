//! Reconstruct preserved logical string carriers and cache only syntactic outcomes.
use super::constants;
use super::interface::{
    LiteralExpressionParsingProjectionServicePort, LiteralExpressionParsingServicePort,
};
use super::types::{LiteralAnswer, LiteralParseOutcome};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::node::types::TokenInputs;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::LiteralExpressionParseRow;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TokenText;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::types::SyntaxCompleteness;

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
pub(super) struct LiteralExpressionParsingService<I, Source, Out = ()> {
    /// Provider recorder.
    instruments: I,
    /// Dependencies of the worker or a reference to that worker for one request.
    literals: Source,
    /// Row destination for one request.
    rows: Out,
}

impl<Q: TreeLookup, Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    LiteralExpressionParsingService<I, TokenInputs<N, Voc, Q>>
{
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(lookup: Q, spelling: Voc, nodes: N, instruments: I) -> Self {
        Self {
            instruments,
            literals: TokenInputs {
                lookup,
                spelling,
                nodes,
            },
            rows: (),
        }
    }
}

impl<Q: TreeLookup, Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    LiteralExpressionParsingServicePort
    for LiteralExpressionParsingService<I, TokenInputs<N, Voc, Q>>
{
    type Nodes = N;
    fn decoded<'f>(&self, columns: &'f FileColumns, at: Position) -> TokenText<'f> {
        self.literals.lookup.decoded_of(columns, at)
    }

    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out>
        = LiteralExpressionParsingService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a,
        Out: 'a;
}
impl<'a, Out, I: Instruments, Worker: LiteralExpressionParsingServicePort<Recorder = I>>
    From<(&'a Worker, &'a mut Out)>
    for LiteralExpressionParsingService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((literals, rows): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            literals,
            rows,
            instruments: literals.instruments(),
        }
    }
}
impl<Q: TreeLookup, Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort, Out>
    LiteralExpressionParsingProjectionServicePort<Out>
    for LiteralExpressionParsingService<
        &I,
        &LiteralExpressionParsingService<I, TokenInputs<N, Voc, Q>>,
        &mut Out,
    >
{
    fn parse_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = LiteralAnswer>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<LiteralExpressionParseRow>,
    {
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
            self.rows.write(LiteralExpressionParseRow {
                id: self.literals.literals.nodes.node_cell(syntax, id),
                dialect: self.literals.literals.spelling.fixed_word(
                    words,
                    memo,
                    NameText::from(constants::PYTHON_STRING_ANNOTATION),
                ),
                outcome: self.literals.literals.spelling.fixed_word(
                    words,
                    memo,
                    outcome_name(outcome),
                ),
                file: syntax.file,
                span: self.literals.literals.nodes.span_at(syntax, id),
            });
        }
        if whole == SyntaxCompleteness::Incomplete {
            self.rows
                .partial(ReportText::from(INCOMPLETE), Missing::Any);
        }

        self.instruments.leave(mark, &[]);
    }
}
