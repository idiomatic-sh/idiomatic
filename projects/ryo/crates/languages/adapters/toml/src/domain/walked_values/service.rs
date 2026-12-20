//! Decode TOML values and write their typed relation rows in document order.
use super::interface::WalkedValuesServicePort;
use super::types::{DecodedSymbol, DocumentEntry, StringLiteralCandidate, ValuePosition};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{DecodedToken, ModelledFile, TomlSyntax};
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
            let value = fact.value.map_or(ValuePosition::Absent, ValuePosition::At);
            let text = fact
                .value
                .map_or(Symbol::NO_SYMBOL, |at| self.spanned(&syntax, words, at));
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
            let at = ValuePosition::At(fact.occurrence);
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
    ) -> impl Iterator<Item = StringLiteralCandidate> + 'a {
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
        .map(move |id| match self.view.decoded(&syntax, id) {
            DecodedToken::Recorded(value) => StringLiteralCandidate::Row(StringLiteralRow {
                occurrence: self.view.node_cell(&syntax, id),
                owner: self.view.node_cell(&syntax, self.view.parent(&syntax, id)),
                value: self.view.word(words, NameText::from(value.0)),
                file: syntax.file,
                span: self.view.span_at(&syntax, id),
                import: Flag::Lowered,
            }),
            DecodedToken::Unrecorded => StringLiteralCandidate::Undecoded,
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
    ) -> DecodedSymbol {
        match self.view.decoded(syntax, at) {
            DecodedToken::Recorded(slice) => {
                DecodedSymbol::Interned(self.view.word(words, NameText::from(slice.0)))
            }
            DecodedToken::Unrecorded => DecodedSymbol::Unrecorded,
        }
    }

    fn said(&self, syntax: &TomlSyntax<'_>, words: &mut Dictionary, at: ValuePosition) -> Symbol {
        let ValuePosition::At(each) = at else {
            return Symbol::NO_SYMBOL;
        };
        if Option::<ValueKind>::from(self.view.kind(syntax, each)) != Some(ValueKind::String) {
            return Symbol::NO_SYMBOL;
        }
        match self.decoded_name(syntax, words, each) {
            DecodedSymbol::Interned(symbol) => symbol,
            DecodedSymbol::Unrecorded => Symbol::NO_SYMBOL,
        }
    }

    fn boolean(&self, syntax: &TomlSyntax<'_>, at: ValuePosition) -> Flag {
        let ValuePosition::At(each) = at else {
            return Flag::Lowered;
        };
        if Option::<ValueKind>::from(self.view.kind(syntax, each)) != Some(ValueKind::Boolean) {
            return Flag::Lowered;
        }
        // a decoded value that does not read as the kind its node says is no value, which the column holds as its default
        match self.view.decoded(syntax, each) {
            DecodedToken::Recorded(slice) if slice.0.parse::<bool>() == Ok(true) => Flag::Raised,
            DecodedToken::Recorded(_) | DecodedToken::Unrecorded => Flag::Lowered,
        }
    }

    fn integer(&self, syntax: &TomlSyntax<'_>, at: ValuePosition) -> Integer {
        let ValuePosition::At(each) = at else {
            return Integer::from(0_i64);
        };
        if Option::<ValueKind>::from(self.view.kind(syntax, each)) != Some(ValueKind::Integer) {
            return Integer::from(0_i64);
        }
        match self.view.decoded(syntax, each) {
            DecodedToken::Recorded(slice) => match slice.0.parse::<i64>() {
                Ok(value) => Integer::from(value),
                Err(_) => Integer::from(0_i64),
            },
            DecodedToken::Unrecorded => Integer::from(0_i64),
        }
    }

    fn decoded_as(
        &self,
        syntax: &TomlSyntax<'_>,
        words: &mut Dictionary,
        at: ValuePosition,
        wanted: ValueKind,
    ) -> Symbol {
        let ValuePosition::At(each) = at else {
            return Symbol::NO_SYMBOL;
        };
        if Option::<ValueKind>::from(self.view.kind(syntax, each)) != Some(wanted) {
            return Symbol::NO_SYMBOL;
        }
        match self.decoded_name(syntax, words, each) {
            DecodedSymbol::Interned(symbol) => symbol,
            DecodedSymbol::Unrecorded => Symbol::NO_SYMBOL,
        }
    }

    fn radix(&self, syntax: &TomlSyntax<'_>, at: ValuePosition) -> Integer {
        let ValuePosition::At(each) = at else {
            return Integer::from(0_i64);
        };
        if Option::<ValueKind>::from(self.view.kind(syntax, each)) != Some(ValueKind::Integer) {
            return Integer::from(0_i64);
        }
        let text = self.view.written(syntax, each).0;
        Integer::from(
            RADIX_PREFIXES
                .iter()
                .find(|(prefix, _)| text.starts_with(prefix))
                .map_or(DECIMAL, |(_, base)| *base),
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
