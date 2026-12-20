//! Physical native-token link data; no retained parser or cache state.
use crate::domain::tokens::types::Token;
use ryo_language::Position;
use std::ops::Deref;
use std::ops::DerefMut;

/// Three independent structural edge families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkKind {
    /// Consecutive physical lexer tokens, whitespace gaps excluded.
    Next,
    /// A type-matching opening and closing delimiter.
    Matching,
    /// Token to its immediately enclosing opener; closing tokens exclude their own pair.
    Enclosing,
}

/// One edge between existing native token identities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenLink {
    /// Existing source token identity.
    pub source: Position,
    /// Existing target token identity.
    pub target: Position,
    /// Structural edge vocabulary.
    pub kind: LinkKind,
}

/// An unmatched opening delimiter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Opener {
    /// The delimiter's token type.
    pub token: Token,
    /// Its place.
    pub at: Position,
}

/// Whether pairing knowledge is whole or was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pairing {
    /// Every delimiter so far paired.
    Whole,
    /// Pairing knowledge was lost or could not be fully built.
    Lost,
}

/// A token of the file: its id and its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenAt {
    /// Its id.
    pub id: Position,
    /// Its kind.
    pub token: Token,
}

/// Reusable stack of unmatched opening delimiters.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OpenerStack(pub Vec<Opener>);

impl Deref for OpenerStack {
    type Target = Vec<Opener>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for OpenerStack {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
