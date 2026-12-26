//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl. A kind of node or token is a node, a token or an extra: the Rust grammar's names as
//! rust-analyzer's parser spells them, in kebab case (`fn`, `path-segment`, `for-kw`,
//! `whitespace`).
use super::constants::UNREADABLE;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ValidatedSource;
use std::borrow::Cow;

/// What a node or a token of a Rust syntax tree is: a node or a token of rust-analyzer's parser, or an extra it lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// A node.
    Node(Node),
    /// A token.
    Token(Token),
    /// A kind the standard lacks.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Other));

/// The text of an element as the file wrote it, borrowed from the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LexemeText<'a>(pub &'a str);

/// Original source text, with one replacement byte per malformed byte.
pub(crate) struct Repaired<'a>(pub(crate) Cow<'a, str>);

/// Borrow intact ranges, and copy only the requested range across malformed runs.
impl<'a> From<(&ValidatedSource<'a>, ByteSpan)> for Repaired<'a> {
    fn from((source, span): (&ValidatedSource<'a>, ByteSpan)) -> Self {
        match SymbolText::from((source, span)) {
            SymbolText::Text(text) => return Self(Cow::Borrowed(text.into())),
            SymbolText::NoBytes => return Self(Cow::Borrowed(<&str>::default())),
            SymbolText::NotUtf8 => {}
        }
        let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
        let mut text = String::with_capacity(end - start);
        let prefix = <&str>::from(source);
        if let Some(first) = prefix.get(start..) {
            text.push_str(first);
        }
        let runs = source.as_ref();
        let first = runs.partition_point(|run| run.start + run.text.len() <= start);
        for run in runs.iter().skip(first).take_while(|run| run.start < end) {
            text.extend((start + text.len()..run.start).map(|_| UNREADABLE));
            if let Some(valid) = run
                .text
                .get(start.saturating_sub(run.start)..run.text.len().min(end - run.start))
            {
                text.push_str(valid);
            }
        }
        text.extend((start + text.len()..end).map(|_| UNREADABLE));
        Self(Cow::Owned(text))
    }
}

/// Qualified directive path.
pub(crate) struct DirectiveName(pub(crate) String);

/// A specific level can override a general warning directive.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    /// Disabled or expected.
    Silent,
    /// Subject to the warnings group.
    Warn,
    /// An error independent of warning policy.
    Error,
}

/// A parsed level directive on its owning syntax range.
pub(crate) struct Directive {
    /// Declaration or inner scope.
    pub(crate) span: ByteSpan,
    /// One qualified path.
    pub(crate) name: DirectiveName,
    /// Effect on an enclosed finding.
    pub(crate) effect: Level,
}
