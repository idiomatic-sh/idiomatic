//! What the parser gives, which the adapter does not control, and its conversion into the language's kinds: the one declaration of
//! how each of the library's events, strings and scalars is a kind of the language's trees.
use super::types::{ParseReport, Piece, ReportMessage, TomlText};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::Offset;
use ryo_language::TableOrdinal;
use toml::Table;
use toml::de::DeTable;
use toml_parser::decoder::{Encoding, ScalarKind};
use toml_parser::lexer::{Token as Lexeme, TokenKind};
use toml_parser::parser::{Event, EventKind};
use toml_parser::{ParseError, Span};

/// How the library names a part of a file, as the language's kind of the same meaning. A key or a value is the kind of its encoding
/// or its class, and a comma the array's or the inline table's by the construct it is in, which only the reader of the events
/// knows; the library's event for each stands at the kind it is when nothing says more.
pub(super) struct PieceSchema(pub Piece);

impl From<PieceSchema> for Kind {
    fn from(schema: PieceSchema) -> Self {
        match schema.0 {
            Piece::Event(event) => match event {
                EventKind::StdTableOpen => Self::Token(Token::StdTableOpen),
                EventKind::StdTableClose => Self::Token(Token::StdTableClose),
                EventKind::ArrayTableOpen => Self::Token(Token::ArrayTableOpen),
                EventKind::ArrayTableClose => Self::Token(Token::ArrayTableClose),
                EventKind::InlineTableOpen => Self::Token(Token::InlineTableOpen),
                EventKind::InlineTableClose => Self::Token(Token::InlineTableClose),
                EventKind::ArrayOpen => Self::Token(Token::ArrayOpen),
                EventKind::ArrayClose => Self::Token(Token::ArrayClose),
                EventKind::SimpleKey => Self::Token(Token::UnquotedKey),
                EventKind::KeySep => Self::Token(Token::DotSep),
                EventKind::KeyValSep => Self::Token(Token::KeyvalSep),
                EventKind::Scalar | EventKind::Error => Self::Extra(Extra::Error),
                EventKind::ValueSep => Self::Token(Token::ArraySep),
                EventKind::Whitespace => Self::Token(Token::Ws),
                EventKind::Comment => Self::Token(Token::Comment),
                EventKind::Newline => Self::Token(Token::Newline),
            },
            Piece::String(encoding) => match encoding {
                Encoding::BasicString => Self::Token(Token::BasicString),
                Encoding::LiteralString => Self::Token(Token::LiteralString),
                Encoding::MlBasicString => Self::Token(Token::MlBasicString),
                Encoding::MlLiteralString => Self::Token(Token::MlLiteralString),
            },
            // An unquoted string is no TOML value: the library reads it only to recover.
            Piece::Scalar(class) => match class {
                ScalarKind::String => Self::Extra(Extra::Error),
                ScalarKind::Boolean(_) => Self::Token(Token::Boolean),
                ScalarKind::DateTime => Self::Token(Token::DateTime),
                ScalarKind::Float => Self::Token(Token::Float),
                ScalarKind::Integer(_) => Self::Token(Token::Integer),
            },
        }
    }
}

/// The language's kind for a part of a file the library names `piece`.
pub(super) fn piece_kind(piece: Piece) -> Kind {
    Kind::from(PieceSchema(piece))
}

/// The language's kind for an event of the library.
pub(super) fn event_kind(event: EventKind) -> Kind {
    piece_kind(Piece::Event(event))
}

/// The language's kind for a string the library encodes as `encoding`.
pub(super) fn string_kind(encoding: Encoding) -> Kind {
    piece_kind(Piece::String(encoding))
}

/// The language's kind for an unquoted scalar the library classified as `kind`.
pub(super) fn scalar_kind(kind: ScalarKind) -> Kind {
    piece_kind(Piece::Scalar(kind))
}

/// What the library says is wrong with the document `text`, once each, in the order it says it: the `toml` crate's recoverable parse,
/// which reports every error of syntax and of meaning; when it finds none, reading the document as values, which says what is wrong
/// with a number; and what the decoder refused of a key or a string (`refusals`).
pub(super) fn reports(text: TomlText<'_>, refusals: &[ParseError]) -> Vec<ParseReport> {
    let (_, mut errors) = DeTable::parse_recoverable(text.0);
    if errors.is_empty()
        && let Err(error) = toml::from_str::<Table>(text.0)
    {
        errors.push(error);
    }
    let parsed = errors
        .iter()
        .map(|error| (ReportMessage(error.message().to_owned()), error.span()));
    let decoded = refusals.iter().map(|error| {
        let location = error
            .unexpected()
            .or_else(|| error.context())
            .map(|span| span.start()..span.end());
        (ReportMessage(error.description().to_owned()), location)
    });
    let mut said: Vec<ParseReport> = Vec::new();
    for (message, location) in parsed.chain(decoded) {
        // A document-wide diagnostic points to byte zero and highlights no text.
        let span = location.unwrap_or(0..0);
        let each = ParseReport {
            message,
            start: Count::from(span.start),
            end: Count::from(span.end),
        };
        if !said.contains(&each) {
            said.push(each);
        }
    }
    said
}

/// The offset of a byte index of the text.
pub(super) fn offset(index: Count) -> Offset {
    Offset::from(TableOrdinal::from_index(usize::from(index)).0)
}

/// Where a span of the parser starts.
pub(super) fn start_of(span: Span) -> Offset {
    offset(Count::from(span.start()))
}

/// Where a span of the parser ends.
pub(super) fn end_of(span: Span) -> Offset {
    offset(Count::from(span.end()))
}

/// The parser guard limits dotted key parts as well as recursive values. Keys are
/// flat in the syntax tree. Recover just their dots and spelling from the lexer
/// when the guard reports the rest of a long key as errors.
pub(super) fn key_event(tokens: &[Lexeme], previous: EventKind, event: Event) -> Event {
    let span = event.span();
    let Ok(index) = tokens.binary_search_by_key(&span.start(), |token| token.span().start()) else {
        return event;
    };
    let Some(token) = tokens.get(index).filter(|token| token.span() == span) else {
        return event;
    };
    let kind = if previous == EventKind::SimpleKey && token.kind() == TokenKind::Dot {
        EventKind::KeySep
    } else if matches!(
        previous,
        EventKind::KeySep
            | EventKind::Newline
            | EventKind::StdTableOpen
            | EventKind::ArrayTableOpen
            | EventKind::InlineTableOpen
            | EventKind::ValueSep
    ) && (token.kind() == TokenKind::Atom || token.kind().encoding().is_some())
    {
        EventKind::SimpleKey
    } else {
        return event;
    };
    Event::new_unchecked(kind, token.kind().encoding(), span)
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
