//! Implementation of `WalkedValues`: free operations over a walked file's syntax that say what a key or a value is as a row's cell: the
//! text it is written as, what the library decoded of it, and the whole number, yes or no and base it stands for.

use super::interface::WalkedValues;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TomlSyntax;
use crate::domain::model::constants::{DECIMAL, RADIX_PREFIXES};
use crate::domain::model::types::Stringness;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::value_kind;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_documents::interface::WalkedDocuments as _;
use crate::domain::walked_documents::service::WalkedDocumentsService;
use ryo_language::{Dictionary, Flag, Integer, NO_SYMBOL, NameText, Position, Symbol, ValueKind};

/// Stateless service implementing `WalkedValues`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkedValuesService;

impl WalkedValues for WalkedValuesService {
    fn key_name(&self, syntax: &TomlSyntax<'_>, words: &mut Dictionary, at: Position) -> Symbol {
        FileViewService.word(
            words,
            NameText::from(WalkedDocumentsService.key_text(syntax, at).0),
        )
    }

    fn spanned(&self, syntax: &TomlSyntax<'_>, words: &mut Dictionary, at: Position) -> Symbol {
        FileViewService.word(words, NameText::from(FileViewService.written(syntax, at).0))
    }

    fn decoded_name(
        &self,
        syntax: &TomlSyntax<'_>,
        words: &mut Dictionary,
        at: Position,
    ) -> Option<Symbol> {
        FileViewService
            .decoded(syntax, at)
            .map(|slice| FileViewService.word(words, NameText::from(slice.0)))
    }

    fn said(
        &self,
        syntax: &TomlSyntax<'_>,
        words: &mut Dictionary,
        at: Option<Position>,
    ) -> Symbol {
        at.filter(|each| value_kind(FileViewService.kind(syntax, *each)) == Some(ValueKind::String))
            .and_then(|each| self.decoded_name(syntax, words, each))
            .unwrap_or(NO_SYMBOL)
    }

    fn boolean(&self, syntax: &TomlSyntax<'_>, at: Option<Position>) -> Flag {
        let raised = at
            .filter(|each| {
                value_kind(FileViewService.kind(syntax, *each)) == Some(ValueKind::Boolean)
            })
            .and_then(|each| FileViewService.decoded(syntax, each))
            // a decoded value that does not read as the kind its node says is no value, which the column holds as its default
            .is_some_and(|slice| slice.0.parse::<bool>().unwrap_or_default());
        if raised { Flag::Raised } else { Flag::Lowered }
    }

    fn integer(&self, syntax: &TomlSyntax<'_>, at: Option<Position>) -> Integer {
        Integer::from(
            at.filter(|each| {
                value_kind(FileViewService.kind(syntax, *each)) == Some(ValueKind::Integer)
            })
            .and_then(|each| FileViewService.decoded(syntax, each))
            // a decoded value that does not read as the kind its node says is no value, which the column holds as its default
            .map(|slice| slice.0.parse::<i64>().unwrap_or_default())
            .unwrap_or_default(),
        )
    }

    fn decoded_as(
        &self,
        syntax: &TomlSyntax<'_>,
        words: &mut Dictionary,
        at: Option<Position>,
        wanted: ValueKind,
    ) -> Symbol {
        at.filter(|each| value_kind(FileViewService.kind(syntax, *each)) == Some(wanted))
            .and_then(|each| self.decoded_name(syntax, words, each))
            .unwrap_or(NO_SYMBOL)
    }

    fn radix(&self, syntax: &TomlSyntax<'_>, at: Option<Position>) -> Integer {
        Integer::from(
            at.filter(|each| {
                value_kind(FileViewService.kind(syntax, *each)) == Some(ValueKind::Integer)
            })
            .map_or(0_i64, |each| {
                let text = FileViewService.written(syntax, each).0;
                RADIX_PREFIXES
                    .iter()
                    .find(|(prefix, _)| text.starts_with(prefix))
                    .map_or(DECIMAL, |(_, base)| *base)
            }),
        )
    }

    fn stringness(&self, syntax: &TomlSyntax<'_>, at: Position) -> Stringness {
        if FileViewService.kind(syntax, FileViewService.parent(syntax, at)) != Kind::Node(Node::Key)
            && value_kind(FileViewService.kind(syntax, at)) == Some(ValueKind::String)
        {
            Stringness::Value
        } else {
            Stringness::Other
        }
    }
}
