//! Implementation of `PatternsServicePort`: reads lazily parsed regular-expression pattern elements.
use super::constants::{BODY, MALFORMED, MALFORMED_FLAGS, MAX, MIN, PARSED};
use super::interface::PatternChildRowsServicePort;
use super::interface::PatternParseRowsServicePort;
use super::interface::PatternSyntaxRowsServicePort;
use super::interface::PatternsServicePort;
use super::types::PatternRole;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    PatternElementFact, PatternFlagStatus, PatternNesting, PatternParentKind, TypeScriptFile,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::PatternChildRow;
use ryo_language::PatternParseRow;
use ryo_language::PatternSyntaxRow;
use ryo_language::PointName;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;
use ryo_language::author::concepts::symbol_table::types::SymbolText;

/// Reads patterns with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct PatternsService<Owner, V = (), S = (), Output = ()> {
    /// The worker owns its recorder. A projection borrows the entire worker.
    owner: Owner,
    /// A bound projection borrows one concrete destination for its entire lifetime.
    output: Output,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
}

impl<I, V, S> PatternsService<I, V, S>
where
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S) -> Self {
        Self {
            owner: instruments,
            output: (),
            views,
            syntax,
        }
    }
}

impl<I, V, S> PatternsServicePort for PatternsService<I, V, S>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    type Instruments = I;

    type PatternParseRows<'a, Out: RowsServicePort<PatternParseRow> + 'a>
        = PatternsService<&'a Self, (), (), &'a mut Out>
    where
        Self: 'a;

    type PatternSyntaxRows<'a, Out: RowsServicePort<PatternSyntaxRow> + 'a>
        = PatternsService<&'a Self, (), (), &'a mut Out>
    where
        Self: 'a;

    type PatternChildRows<'a, Out: RowsServicePort<PatternChildRow> + 'a>
        = PatternsService<&'a Self, (), (), &'a mut Out>
    where
        Self: 'a;

    fn text(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        element: &PatternElementFact,
    ) -> Symbol {
        self.syntax.derived(
            symbols,
            NameText::from(SymbolText::from((
                tree.source,
                element.span.start,
                element.span.end,
            ))),
        )
    }

    fn role(&self, element: &PatternElementFact) -> PatternRole {
        if element.parent_kind == PatternParentKind::Range {
            if u32::from(element.ordinal) == 0_u32 {
                PatternRole::Min
            } else {
                PatternRole::Max
            }
        } else {
            PatternRole::Body
        }
    }

    fn field(&self, symbols: &mut WordSink<'_>, element: &PatternElementFact) -> Symbol {
        let name = match self.role(element) {
            PatternRole::Body => BODY,
            PatternRole::Min => MIN,
            PatternRole::Max => MAX,
        };
        self.syntax.derived(symbols, NameText::from(name))
    }
}

impl<I, V, S, Out: RowsServicePort<PatternParseRow>> PatternParseRowsServicePort
    for PatternsService<&PatternsService<I, V, S>, (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    fn pattern_parse_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PatternsService.pattern_parse_rows)
        )));
        if let Some(patterns) = file.patterns {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for fact in &patterns.carriers {
                if reader.syntax.kind(file, fact.host) != Kind::Node(Node::Literal) {
                    continue;
                }
                let outcome = match (&fact.refusal, fact.flag_status) {
                    (None, _) => PARSED,
                    (Some(_), PatternFlagStatus::Accepted) => MALFORMED,
                    (Some(_), PatternFlagStatus::Refused) => MALFORMED_FLAGS,
                };
                rows.write(PatternParseRow {
                    carrier: reader.views.node_cell(file, fact.host),
                    flags: reader
                        .syntax
                        .derived(&mut words, NameText::from(fact.flags.0.as_str())),
                    outcome: reader.syntax.derived(&mut words, NameText::from(outcome)),
                    error: fact.refusal.as_ref().map_or(Symbol::NO_SYMBOL, |message| {
                        reader
                            .syntax
                            .derived(&mut words, NameText::from(message.0.as_str()))
                    }),
                    file: file.file,
                    span: fact
                        .place
                        .unwrap_or_else(|| reader.views.span_at(file, fact.host)),
                });
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<I, V, S, Out: RowsServicePort<PatternSyntaxRow>> PatternSyntaxRowsServicePort
    for PatternsService<&PatternsService<I, V, S>, (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    fn pattern_syntax_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PatternsService.pattern_syntax_rows)
        )));
        if let Some(patterns) = file.patterns {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for element in &patterns.elements {
                let kind = reader.syntax.derived(
                    &mut words,
                    syntax_types::kind_name(Kind::Pattern(element.kind)),
                );
                let text = reader.text(file, &mut words, element);
                rows.write(PatternSyntaxRow {
                    id: reader.views.node_cell(file, element.id),
                    carrier: reader.views.node_cell(file, element.carrier),
                    kind,
                    text,
                    value: element.value,
                    file: file.file,
                    span: element.span,
                });
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<I, V, S, Out: RowsServicePort<PatternChildRow>> PatternChildRowsServicePort
    for PatternsService<&PatternsService<I, V, S>, (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    fn pattern_child_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PatternsService.pattern_child_rows)
        )));
        if let Some(patterns) = file.patterns {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for element in &patterns.elements {
                if element.nesting != PatternNesting::Nested {
                    continue;
                }
                rows.write(PatternChildRow {
                    parent: reader.views.node_cell(file, element.parent),
                    child: reader.views.node_cell(file, element.id),
                    ordinal: Integer::from(i64::from(u32::from(element.ordinal))),
                    field: reader.field(&mut words, element),
                    file: file.file,
                });
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for PatternsService<&'a Worker, (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
        }
    }
}
