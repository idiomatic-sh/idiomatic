//! Implementation of `PatternsServicePort`: reads lazily parsed regular-expression pattern elements.
use super::constants::{BODY, MALFORMED, MALFORMED_FLAGS, MAX, MIN, PARSED};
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
use ryo_language::{
    Dictionary, Instruments, Integer, NameText, PatternChildRow, PatternParseRow, PatternSyntaxRow,
    PointName, Rows, Symbol,
};

/// Reads patterns with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct PatternsService<I, V, S> {
    /// Recorder selected when constructing the worker.
    instruments: I,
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
            instruments,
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

    fn pattern_parse_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<PatternParseRow>,
    ) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PatternsService.pattern_parse_rows)
        )));
        if let Some(patterns) = file.patterns {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for fact in &patterns.carriers {
                if self.syntax.kind(file, fact.host) != Kind::Node(Node::Literal) {
                    continue;
                }
                let outcome = match (&fact.refusal, fact.flag_status) {
                    (None, _) => PARSED,
                    (Some(_), PatternFlagStatus::Accepted) => MALFORMED,
                    (Some(_), PatternFlagStatus::Refused) => MALFORMED_FLAGS,
                };
                rows.write(PatternParseRow {
                    carrier: self.views.node_cell(file, fact.host),
                    flags: self
                        .syntax
                        .derived(&mut words, NameText::from(fact.flags.0.as_str())),
                    outcome: self.syntax.derived(&mut words, NameText::from(outcome)),
                    error: fact.refusal.as_ref().map_or(Symbol::NO_SYMBOL, |message| {
                        self.syntax
                            .derived(&mut words, NameText::from(message.0.as_str()))
                    }),
                    file: file.file,
                    span: fact
                        .place
                        .unwrap_or_else(|| self.views.span_at(file, fact.host)),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn pattern_syntax_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<PatternSyntaxRow>,
    ) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PatternsService.pattern_syntax_rows)
        )));
        if let Some(patterns) = file.patterns {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for element in &patterns.elements {
                let kind = self.syntax.derived(
                    &mut words,
                    syntax_types::kind_name(Kind::Pattern(element.kind)),
                );
                let text = self.text(file, &mut words, element);
                rows.write(PatternSyntaxRow {
                    id: self.views.node_cell(file, element.id),
                    carrier: self.views.node_cell(file, element.carrier),
                    kind,
                    text,
                    value: element.value,
                    file: file.file,
                    span: element.span,
                });
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn pattern_child_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<PatternChildRow>,
    ) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PatternsService.pattern_child_rows)
        )));
        if let Some(patterns) = file.patterns {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for element in &patterns.elements {
                if element.nesting != PatternNesting::Nested {
                    continue;
                }
                rows.write(PatternChildRow {
                    parent: self.views.node_cell(file, element.parent),
                    child: self.views.node_cell(file, element.id),
                    ordinal: Integer::from(i64::from(u32::from(element.ordinal))),
                    field: self.field(&mut words, element),
                    file: file.file,
                });
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn text(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        element: &PatternElementFact,
    ) -> Symbol {
        self.syntax.derived(
            symbols,
            tree.source.row_text(element.span.start, element.span.end),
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
