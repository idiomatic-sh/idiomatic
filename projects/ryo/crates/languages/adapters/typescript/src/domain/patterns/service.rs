//! Implementation of `PatternsServicePort`: reads lazily parsed regular-expression pattern elements.

use super::constants::{BODY, MALFORMED, MALFORMED_FLAGS, MAX, MIN, PARSED};
use super::interface::PatternsServicePort;
use super::types::PatternRole;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{PatternElementFact, PatternParentKind, TypeScriptFile};
use crate::domain::file_view::types::{PatternFlagStatus, PatternNesting};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_name;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Integer, NO_SYMBOL};
use ryo_language::{NameText, Symbol};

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
    I: ryo_language::Instruments,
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
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    type Instruments = I;

    fn pattern_parse_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::PatternParseRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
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
                rows.write(ryo_language::PatternParseRow {
                    carrier: self.views.node_cell(file, fact.host),
                    flags: self
                        .syntax
                        .derived(&mut words, NameText::from(fact.flags.0.as_str())),
                    outcome: self.syntax.derived(&mut words, NameText::from(outcome)),
                    error: fact.refusal.as_ref().map_or(NO_SYMBOL, |message| {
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
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::PatternSyntaxRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PatternsService.pattern_syntax_rows)
            )));
        if let Some(patterns) = file.patterns {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for element in &patterns.elements {
                let kind = self
                    .syntax
                    .derived(&mut words, kind_name(Kind::Pattern(element.kind)));
                let text = self.text(file, &mut words, element);
                rows.write(ryo_language::PatternSyntaxRow {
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
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::PatternChildRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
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
                rows.write(ryo_language::PatternChildRow {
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
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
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

    fn field(
        &self,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        element: &PatternElementFact,
    ) -> Symbol {
        let name = match self.role(element) {
            PatternRole::Body => BODY,
            PatternRole::Min => MIN,
            PatternRole::Max => MAX,
        };
        self.syntax.derived(symbols, NameText::from(name))
    }
}
