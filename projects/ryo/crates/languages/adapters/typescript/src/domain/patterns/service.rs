//! Implementation of `Patterns`: reads lazily parsed regular-expression pattern elements.

use super::constants::{BODY, MALFORMED, MALFORMED_FLAGS, MAX, MIN, PARSED, REGEXP_CONSTRUCTOR};
use super::interface::{DetectCarriers, Patterns};
use super::types::{CarrierPresence, CarrierReader, PatternRole};
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{PatternElementFact, PatternParentKind, TypeScriptFile};
use crate::domain::file_view::types::{PatternFlagStatus, PatternNesting};
use crate::domain::file_view::types::{TokenOrdinal, TokenSpellings};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kind_name, kind_of};
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, FileTree, Instruments, Position, TreeRead as _, Trees};
use ryo_language::{Integer, NO_SYMBOL, NameText, Symbol};

/// Whole-file pattern projection bound to the requesting worker.
#[derive(Debug)]
pub(crate) struct PatternsService<I, S, V> {
    /// Worker recorder.
    instruments: I,
    /// Syntax tree reads and word interning.
    syntax: S,
    /// File coordinates and node identities.
    views: V,
}

impl<I: Instruments, S: SyntaxReading, V: FileView> PatternsService<I, S, V> {
    /// Bind the reader to the selected worker and its dependencies.
    pub(crate) const fn new(instruments: I, syntax: S, views: V) -> Self {
        Self {
            instruments,
            syntax,
            views,
        }
    }
}
impl<I: Instruments, S: SyntaxReading, V: FileView> Patterns for PatternsService<I, S, V> {
    type Carriers<T: Trees> = CarrierReader<T>;

    fn pattern_parse_rows(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut ryo_language::Dictionary<impl Instruments>,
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
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut ryo_language::Dictionary<impl Instruments>,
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
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut ryo_language::Dictionary<impl Instruments>,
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
        tree: &TypeScriptFile<'_, impl Instruments>,
        symbols: &mut WordSink<'_, impl Instruments>,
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
        symbols: &mut WordSink<'_, impl Instruments>,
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

/// Returns the decoded text of `token_pos` from `decoded`, if present.
fn decoded_token_text<'a>(
    tree: &FileTree<impl Instruments>,
    decoded: &'a TokenSpellings,
    token_pos: Position,
) -> Option<NameText<'a>> {
    let Ok(index) = usize::try_from(u32::from(token_pos)) else {
        return None;
    };
    let ordinal = index.checked_sub(usize::from(tree.node_count()))?;
    let Ok(ordinal_u32) = u32::try_from(ordinal) else {
        return None;
    };
    let Ok(found) = decoded
        .places
        .binary_search_by_key(&TokenOrdinal(ordinal_u32), |entry| entry.token)
    else {
        return None;
    };
    let entry = *decoded.places.get(found)?;
    let Ok(from) = usize::try_from(u32::from(entry.start)) else {
        return None;
    };
    let Ok(to) = usize::try_from(u32::from(entry.end)) else {
        return None;
    };
    decoded.texts.0.get(from..to).map(NameText::from)
}

impl<T: Trees> DetectCarriers for CarrierReader<T> {
    /// Checks whether `tree` contains any `RegExp(...)` or `new RegExp(...)` call expression.
    type Source = T;

    fn new(trees: Self::Source) -> Self {
        Self { trees }
    }

    fn has_regexp_constructor(
        &self,
        tree: &FileTree<impl Instruments>,
        script: ByteSlice<'_>,
        decoded: &TokenSpellings,
    ) -> CarrierPresence {
        let calls = tree.ids_of_kind(kind_bits(Kind::Node(Node::CallExpression)));
        let news = tree.ids_of_kind(kind_bits(Kind::Node(Node::NewExpression)));
        for &call in calls.iter().chain(news.iter()) {
            let Some(callee) = tree
                .children_of(call)
                .iter()
                .copied()
                .find(|&child| matches!(kind_of(tree.kind_of(child)), Kind::Node(_)))
            else {
                continue;
            };
            if kind_of(tree.kind_of(callee)) != Kind::Node(Node::Identifier) {
                continue;
            }
            let name = tree
                .children_of(callee)
                .iter()
                .copied()
                .find(|&child| {
                    matches!(
                        kind_of(tree.kind_of(child)),
                        Kind::Token(Token::Identifier | Token::Keyword)
                    )
                })
                .and_then(|tok| decoded_token_text(tree, decoded, tok))
                .or_else(|| {
                    let source = <&str>::from(self.trees.readable_text(script).0);
                    let span = tree.span_of(callee);
                    let Ok(from) = usize::try_from(u32::from(span.start)) else {
                        return None;
                    };
                    let Ok(to) = usize::try_from(u32::from(span.end)) else {
                        return None;
                    };
                    source.get(from..to).map(NameText::from)
                });
            if name.is_some_and(|word| <&str>::from(word) == REGEXP_CONSTRUCTOR) {
                return CarrierPresence::Present;
            }
        }
        CarrierPresence::Absent
    }

    /// Checks whether `tree` carries any regex literal (`/.../`) or `RegExp(...)` call.
    fn has_pattern_carriers(
        &self,
        tree: &FileTree<impl Instruments>,
        script: ByteSlice<'_>,
        decoded: &TokenSpellings,
    ) -> CarrierPresence {
        let bytes = <&[u8]>::from(script);
        for &lit in tree.ids_of_kind(kind_bits(Kind::Node(Node::Literal))) {
            let start = usize::try_from(u32::from(tree.span_of(lit).start)).unwrap_or(usize::MAX);
            if bytes.get(start) == Some(&b'/') {
                return CarrierPresence::Present;
            }
        }
        self.has_regexp_constructor(tree, script, decoded)
    }
}
