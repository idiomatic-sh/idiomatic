//! Decode TOML values and write their typed relation rows in document order.
use super::interface::WalkedValuesServicePort;
use super::types::DocumentEntry;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{ModelledFile, TomlSyntax};
use crate::domain::model::constants::{DECIMAL, RADIX_PREFIXES};
use crate::domain::model::types::Stringness;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Dictionary;
use ryo_language::EntryRow;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SequenceElementRow;
use ryo_language::StringLiteralRow;
use ryo_language::Symbol;
use ryo_language::ValueKind;

/// Worker operations for walked values.
#[derive(Clone, Debug)]
pub(super) struct WalkedValuesService<I, V> {
    /// Measurements for this worker.
    instruments: I,
    /// Bound view operations.
    view: V,
}
impl<I: Instruments, V> WalkedValuesService<I, V> {
    /// Bind the inputs selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

impl<I, V> WalkedValuesServicePort<I> for WalkedValuesService<I, V>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    fn entry_rows<'a>(
        &'a self,
        document: ModelledFile<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = DocumentEntry> + 'a {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(WalkedValuesService.entry_rows)
        ));

        let ModelledFile { model, syntax } = document;
        let entries = model.entries.iter().map(move |fact| {
            let value = fact.value;
            let text = value.map_or(Symbol::NO_SYMBOL, |at| self.spanned(&syntax, words, at));
            DocumentEntry {
                readability: fact.readability,
                row: EntryRow {
                    decoded: self.said(&syntax, words, value),
                    key: self.key_name(&syntax, words, fact.occurrence),
                    kind: fact.kind,
                    occurrence: self.view.node_cell(&syntax, fact.occurrence),
                    ordinal: fact.ordinal,
                    owner: self.view.node_cell(&syntax, fact.owner),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, fact.occurrence),
                    text,
                    boolean: self.boolean(&syntax, value),
                    integer: self.integer(&syntax, value),
                    float: self.decoded_as(&syntax, words, value, ValueKind::Float),
                    datetime: self.decoded_as(&syntax, words, value, ValueKind::Datetime),
                    radix: self.radix(&syntax, value),
                },
            }
        });
        self.instruments.measure_pulls(point, entries)
    }
    fn sequence_element_rows<'a>(
        &'a self,
        document: ModelledFile<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = SequenceElementRow> + 'a {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(WalkedValuesService.sequence_element_rows)
        ));

        let ModelledFile { model, syntax } = document;
        let entries = model.elements.iter().map(move |fact| {
            let at = Some(fact.occurrence);
            SequenceElementRow {
                decoded: self.said(&syntax, words, at),
                kind: fact.kind,
                occurrence: self.view.node_cell(&syntax, fact.occurrence),
                ordinal: fact.ordinal,
                owner: self.view.node_cell(&syntax, fact.owner),
                file: syntax.file,
                span: self.view.span_at(&syntax, fact.occurrence),
                text: self.spanned(&syntax, words, fact.occurrence),
                boolean: self.boolean(&syntax, at),
                integer: self.integer(&syntax, at),
                float: self.decoded_as(&syntax, words, at, ValueKind::Float),
                datetime: self.decoded_as(&syntax, words, at, ValueKind::Datetime),
                radix: self.radix(&syntax, at),
            }
        });
        self.instruments.measure_pulls(point, entries)
    }
    fn string_literal_rows<'a>(
        &'a self,
        syntax: TomlSyntax<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = Option<StringLiteralRow>> + 'a {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(WalkedValuesService.string_literal_rows)
        ));

        let entries = [
            Token::BasicString,
            Token::LiteralString,
            Token::MlBasicString,
            Token::MlLiteralString,
        ]
        .into_iter()
        .flat_map(move |kind| {
            syntax.table[syntax_types::kind_bits(Kind::Token(kind))]
                .iter()
                .copied()
        })
        .filter(move |&id| self.stringness(&syntax, id) == Stringness::Value)
        .map(move |id| {
            self.view
                .decoded(&syntax, id)
                .map(|value| StringLiteralRow {
                    occurrence: self.view.node_cell(&syntax, id),
                    owner: self.view.node_cell(&syntax, self.view.parent(&syntax, id)),
                    value: self.view.word(words, NameText::from(value.0)),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, id),
                    import: Flag::Lowered,
                })
        });
        self.instruments.measure_pulls(point, entries)
    }
    fn key_name(&self, syntax: &TomlSyntax<'_>, words: &mut Dictionary, at: Position) -> Symbol {
        self.view
            .word(words, NameText::from(self.view.key_text(syntax, at).0))
    }

    fn spanned(&self, syntax: &TomlSyntax<'_>, words: &mut Dictionary, at: Position) -> Symbol {
        self.view
            .word(words, NameText::from(self.view.written(syntax, at).0))
    }

    fn decoded_name(
        &self,
        syntax: &TomlSyntax<'_>,
        words: &mut Dictionary,
        at: Position,
    ) -> Option<Symbol> {
        self.view
            .decoded(syntax, at)
            .map(|slice| self.view.word(words, NameText::from(slice.0)))
    }

    fn said(
        &self,
        syntax: &TomlSyntax<'_>,
        words: &mut Dictionary,
        at: Option<Position>,
    ) -> Symbol {
        at.filter(|each| {
            Option::<ValueKind>::from(self.view.kind(syntax, *each)) == Some(ValueKind::String)
        })
        .and_then(|each| self.decoded_name(syntax, words, each))
        .unwrap_or(Symbol::NO_SYMBOL)
    }

    fn boolean(&self, syntax: &TomlSyntax<'_>, at: Option<Position>) -> Flag {
        let raised = at
            .filter(|each| {
                Option::<ValueKind>::from(self.view.kind(syntax, *each)) == Some(ValueKind::Boolean)
            })
            .and_then(|each| self.view.decoded(syntax, each))
            // a decoded value that does not read as the kind its node says is no value, which the column holds as its default
            .is_some_and(|slice| slice.0.parse::<bool>() == Ok(true));
        if raised { Flag::Raised } else { Flag::Lowered }
    }

    fn integer(&self, syntax: &TomlSyntax<'_>, at: Option<Position>) -> Integer {
        let parsed = at
            .filter(|each| {
                Option::<ValueKind>::from(self.view.kind(syntax, *each)) == Some(ValueKind::Integer)
            })
            .and_then(|each| self.view.decoded(syntax, each))
            .map(|slice| slice.0.parse::<i64>());
        match parsed {
            Some(Ok(value)) => Integer::from(value),
            Some(Err(_)) | None => Integer::from(0_i64),
        }
    }

    fn decoded_as(
        &self,
        syntax: &TomlSyntax<'_>,
        words: &mut Dictionary,
        at: Option<Position>,
        wanted: ValueKind,
    ) -> Symbol {
        at.filter(|each| Option::<ValueKind>::from(self.view.kind(syntax, *each)) == Some(wanted))
            .and_then(|each| self.decoded_name(syntax, words, each))
            .unwrap_or(Symbol::NO_SYMBOL)
    }

    fn radix(&self, syntax: &TomlSyntax<'_>, at: Option<Position>) -> Integer {
        Integer::from(
            at.filter(|each| {
                Option::<ValueKind>::from(self.view.kind(syntax, *each)) == Some(ValueKind::Integer)
            })
            .map_or(0_i64, |each| {
                let text = self.view.written(syntax, each).0;
                RADIX_PREFIXES
                    .iter()
                    .find(|(prefix, _)| text.starts_with(prefix))
                    .map_or(DECIMAL, |(_, base)| *base)
            }),
        )
    }

    fn stringness(&self, syntax: &TomlSyntax<'_>, at: Position) -> Stringness {
        if self.view.kind(syntax, self.view.parent(syntax, at)) != Kind::Node(Node::Key)
            && Option::<ValueKind>::from(self.view.kind(syntax, at)) == Some(ValueKind::String)
        {
            Stringness::Value
        } else {
            Stringness::Other
        }
    }
}
