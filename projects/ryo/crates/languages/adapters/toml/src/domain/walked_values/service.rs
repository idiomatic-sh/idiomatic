//! Decode TOML values and write their typed relation rows in document order.

use super::constants::{UNDECODED, UNREADABLE_VALUE};
use super::interface::WalkedValuesServicePort;
use crate::domain::file_view::types::{ModelledFile, TomlSyntax};
use crate::domain::model::constants::{DECIMAL, RADIX_PREFIXES};
use crate::domain::model::types::Readability;
use crate::domain::model::types::Stringness;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::service::value_kind;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Dictionary, Flag, Integer, NO_SYMBOL, NameText, Position, Symbol, ValueKind};
use ryo_language::{
    EntryRow, Missing, ReportText, SequenceElementRow, StringLiteralRow, TreeRead as _,
};

/// Worker operations for walked values.
#[derive(Clone, Debug)]
pub(super) struct WalkedValuesService<I, V, D> {
    /// Measurements for this worker.
    instruments: I,
    /// Bound view operations.
    view: V,
    /// Bound documents operations.
    documents: D,
}
impl<I, V, D> WalkedValuesService<I, V, D> {
    /// Bind the inputs selected by the provider.
    pub(super) const fn new(instruments: I, view: V, documents: D) -> Self {
        Self {
            instruments,
            view,
            documents,
        }
    }
}

impl<I, V, D> WalkedValuesServicePort<I> for WalkedValuesService<I, V, D>
where
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileViewServicePort<I>,
    D: crate::domain::walked_documents::interface::WalkedDocumentsServicePort<I>,
{
    fn entry_rows(
        &self,
        document: ModelledFile<'_, I>,
        words: &mut Dictionary<I>,
        rows: &mut impl ryo_language::Rows<EntryRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedValuesService.entry_rows)
            )));
        let ModelledFile { model, syntax } = document;
        for fact in &model.entries {
            let value = fact.value;
            if fact.readability == Readability::Unreadable {
                rows.partial(ReportText::from(UNREADABLE_VALUE), Missing::Any);
            }
            let text = value.map_or(NO_SYMBOL, |at| self.spanned(&syntax, words, at));
            rows.write(EntryRow {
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
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn sequence_element_rows(
        &self,
        document: ModelledFile<'_, I>,
        words: &mut Dictionary<I>,
        rows: &mut impl ryo_language::Rows<SequenceElementRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedValuesService.sequence_element_rows)
            )));
        let ModelledFile { model, syntax } = document;
        for fact in &model.elements {
            let at = Some(fact.occurrence);
            rows.write(SequenceElementRow {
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
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn string_literal_rows(
        &self,
        syntax: TomlSyntax<'_, I>,
        words: &mut Dictionary<I>,
        rows: &mut impl ryo_language::Rows<StringLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedValuesService.string_literal_rows)
            )));
        for kind in [
            Token::BasicString,
            Token::LiteralString,
            Token::MlBasicString,
            Token::MlLiteralString,
        ] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Token(kind))) {
                if self.stringness(&syntax, id) != Stringness::Value {
                    continue;
                }
                match self.view.decoded(&syntax, id) {
                    Some(value) => rows.write(StringLiteralRow {
                        occurrence: self.view.node_cell(&syntax, id),
                        owner: self.view.node_cell(&syntax, self.view.parent(&syntax, id)),
                        value: self.view.word(words, NameText::from(value.0)),
                        file: syntax.file,
                        span: self.view.span_at(&syntax, id),
                        import: Flag::Lowered,
                    }),
                    None => rows.partial(ReportText::from(UNDECODED), Missing::Any),
                }
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn key_name(
        &self,
        syntax: &TomlSyntax<'_, I>,
        words: &mut Dictionary<I>,
        at: Position,
    ) -> Symbol {
        self.view
            .word(words, NameText::from(self.documents.key_text(syntax, at).0))
    }

    fn spanned(
        &self,
        syntax: &TomlSyntax<'_, I>,
        words: &mut Dictionary<I>,
        at: Position,
    ) -> Symbol {
        self.view
            .word(words, NameText::from(self.view.written(syntax, at).0))
    }

    fn decoded_name(
        &self,
        syntax: &TomlSyntax<'_, I>,
        words: &mut Dictionary<I>,
        at: Position,
    ) -> Option<Symbol> {
        self.view
            .decoded(syntax, at)
            .map(|slice| self.view.word(words, NameText::from(slice.0)))
    }

    fn said(
        &self,
        syntax: &TomlSyntax<'_, I>,
        words: &mut Dictionary<I>,
        at: Option<Position>,
    ) -> Symbol {
        at.filter(|each| value_kind(self.view.kind(syntax, *each)) == Some(ValueKind::String))
            .and_then(|each| self.decoded_name(syntax, words, each))
            .unwrap_or(NO_SYMBOL)
    }

    fn boolean(&self, syntax: &TomlSyntax<'_, I>, at: Option<Position>) -> Flag {
        let raised = at
            .filter(|each| value_kind(self.view.kind(syntax, *each)) == Some(ValueKind::Boolean))
            .and_then(|each| self.view.decoded(syntax, each))
            // a decoded value that does not read as the kind its node says is no value, which the column holds as its default
            .is_some_and(|slice| slice.0.parse::<bool>() == Ok(true));
        if raised { Flag::Raised } else { Flag::Lowered }
    }

    fn integer(&self, syntax: &TomlSyntax<'_, I>, at: Option<Position>) -> Integer {
        let parsed = at
            .filter(|each| value_kind(self.view.kind(syntax, *each)) == Some(ValueKind::Integer))
            .and_then(|each| self.view.decoded(syntax, each))
            .map(|slice| slice.0.parse::<i64>());
        match parsed {
            Some(Ok(value)) => Integer::from(value),
            Some(Err(_)) | None => Integer::from(0_i64),
        }
    }

    fn decoded_as(
        &self,
        syntax: &TomlSyntax<'_, I>,
        words: &mut Dictionary<I>,
        at: Option<Position>,
        wanted: ValueKind,
    ) -> Symbol {
        at.filter(|each| value_kind(self.view.kind(syntax, *each)) == Some(wanted))
            .and_then(|each| self.decoded_name(syntax, words, each))
            .unwrap_or(NO_SYMBOL)
    }

    fn radix(&self, syntax: &TomlSyntax<'_, I>, at: Option<Position>) -> Integer {
        Integer::from(
            at.filter(|each| value_kind(self.view.kind(syntax, *each)) == Some(ValueKind::Integer))
                .map_or(0_i64, |each| {
                    let text = self.view.written(syntax, each).0;
                    RADIX_PREFIXES
                        .iter()
                        .find(|(prefix, _)| text.starts_with(prefix))
                        .map_or(DECIMAL, |(_, base)| *base)
                }),
        )
    }

    fn stringness(&self, syntax: &TomlSyntax<'_, I>, at: Position) -> Stringness {
        if self.view.kind(syntax, self.view.parent(syntax, at)) != Kind::Node(Node::Key)
            && value_kind(self.view.kind(syntax, at)) == Some(ValueKind::String)
        {
            Stringness::Value
        } else {
            Stringness::Other
        }
    }
}
