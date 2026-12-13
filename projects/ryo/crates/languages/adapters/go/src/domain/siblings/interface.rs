//! Contract for the `siblings` domain concept.

use super::types::{Match, Standing, Triviality, WantedSibling};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Count, Position};

/// Operations for inspecting non-trivia siblings of a walked Go syntax tree element.
pub(crate) trait Siblings {
    /// Reader for declaration siblings.
    type Reader<'i, I: ryo_language::Instruments + 'i>: ReadDeclarations;
    /// Borrow the field classifier’s kit.
    fn declarations<'i, I>(&self, instruments: &'i I) -> Self::Reader<'i, I>
    where
        I: ryo_language::Instruments;

    /// Classifies `each` as trivia or significant.
    fn triviality(&self, each: Kind) -> Triviality;
    /// Classifies whether `each` matches `wanted`.
    fn matching(&self, wanted: WantedSibling, each: Kind) -> Match;
    /// Iterates non-trivia siblings of `at` (including `at`).
    fn siblings<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Counts non-trivia siblings before `at` matching `wanted`.
    fn before(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        wanted: WantedSibling,
    ) -> Count;
    /// Counts all non-trivia siblings of `at` matching `wanted`.
    fn among(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        wanted: WantedSibling,
    ) -> Count;
    /// Counts non-trivia node siblings after `at`.
    fn nodes_after(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Count;
    /// Returns the kind of the immediately preceding non-trivia sibling of `at`.
    fn previous(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Kind>;
    /// Reports whether `at` is the first non-trivia sibling.
    fn first(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Standing;
    /// Reports whether `at` is the last non-trivia sibling.
    fn last(&self, tree: &WalkedTree<'_, impl ryo_language::Instruments>, at: Position)
    -> Standing;
    /// Returns the opening delimiter token of a field list, if any.
    fn opening(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Token>;
}

/// Reads the prefix before a declaration's optional initializer.
pub(crate) trait ReadDeclarations {
    /// Distinguish each name from a type following the name list.
    fn name_or_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> super::types::DeclarationPart;
}
