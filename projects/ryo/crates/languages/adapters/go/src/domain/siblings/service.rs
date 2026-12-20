//! Implementation of `SiblingsServicePort`.

use super::interface::SiblingsServicePort;
use super::types::{
    DeclarationPart, Match, OpeningToken, PreviousSibling, Standing, Triviality, WantedSibling,
};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
/// Traverse the concrete Go tree with the worker's measurement handle.
#[derive(Clone, Debug)]
pub(super) struct SiblingsService<I> {
    /// Worker recorder.
    instruments: I,
}

impl<I: Instruments> SiblingsService<I> {
    /// Bind once for the worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SiblingsServicePort for SiblingsService<I> {
    fn triviality(&self, each: Kind) -> Triviality {
        if matches!(each, Kind::Token(Token::Comment) | Kind::Extra(_)) {
            Triviality::Trivia
        } else {
            Triviality::Significant
        }
    }

    fn matching(&self, wanted: WantedSibling, each: Kind) -> Match {
        let found = match wanted {
            WantedSibling::Node => matches!(each, Kind::Node(_)),
            WantedSibling::NodeOf(node) => each == Kind::Node(node),
            WantedSibling::Token(token) => each == Kind::Token(token),
            WantedSibling::Assigning => matches!(
                each,
                Kind::Token(
                    Token::Assign
                        | Token::Define
                        | Token::AddAssign
                        | Token::SubAssign
                        | Token::MulAssign
                        | Token::QuoAssign
                        | Token::RemAssign
                        | Token::AndAssign
                        | Token::OrAssign
                        | Token::XorAssign
                        | Token::ShlAssign
                        | Token::ShrAssign
                        | Token::AndNotAssign
                )
            ),
        };
        if found { Match::Wanted } else { Match::Other }
    }

    fn siblings<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        Element::from((tree.table, Element::from((tree.table, at)).parent))
            .children
            .iter()
            .copied()
            .filter(move |each| {
                self.triviality(Kind::from((tree.table, *each))) == Triviality::Significant
            })
    }

    fn before(&self, tree: &WalkedTree<'_>, at: Position, wanted: WantedSibling) -> Count {
        Count::from(
            self.siblings(tree, at)
                .take_while(|each| *each != at)
                .filter(|each| {
                    self.matching(wanted, Kind::from((tree.table, *each))) == Match::Wanted
                })
                .count(),
        )
    }

    fn among(&self, tree: &WalkedTree<'_>, at: Position, wanted: WantedSibling) -> Count {
        Count::from(
            self.siblings(tree, at)
                .filter(|each| {
                    self.matching(wanted, Kind::from((tree.table, *each))) == Match::Wanted
                })
                .count(),
        )
    }

    fn nodes_after(&self, tree: &WalkedTree<'_>, at: Position) -> Count {
        Count::from(
            self.siblings(tree, at)
                .skip_while(|each| *each != at)
                .skip(1)
                .filter(|each| Leaf::from((tree.table, *each)) == Leaf::Node)
                .count(),
        )
    }

    fn previous(&self, tree: &WalkedTree<'_>, at: Position) -> PreviousSibling {
        self.siblings(tree, at)
            .take_while(|each| *each != at)
            .last()
            .map(|each| Kind::from((tree.table, each)))
            .into()
    }

    fn first(&self, tree: &WalkedTree<'_>, at: Position) -> Standing {
        if self.siblings(tree, at).next() == Some(at) {
            Standing::Edge
        } else {
            Standing::Inside
        }
    }

    fn last(&self, tree: &WalkedTree<'_>, at: Position) -> Standing {
        if self.siblings(tree, at).last() == Some(at) {
            Standing::Edge
        } else {
            Standing::Inside
        }
    }

    fn opening(&self, tree: &WalkedTree<'_>, list: Position) -> OpeningToken {
        let Some(first) = Element::from((tree.table, list))
            .children
            .iter()
            .copied()
            .find(|each| {
                self.triviality(Kind::from((tree.table, *each))) == Triviality::Significant
            })
        else {
            return OpeningToken::Absent;
        };
        match Kind::from((tree.table, first)) {
            Kind::Token(spelled @ (Token::Lparen | Token::Lbrace | Token::Lbrack)) => {
                OpeningToken::Present(spelled)
            }
            Kind::Token(_) | Kind::Node(_) | Kind::Extra(_) => OpeningToken::Absent,
        }
    }
    fn name_or_type(&self, tree: &WalkedTree<'_>, at: Position) -> DeclarationPart {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DeclarationReader.name_or_type)
        )));
        let part = if usize::from(self.before(tree, at, WantedSibling::Node)) == 0
            || self.previous(tree, at) == PreviousSibling::Present(Kind::Token(Token::Comma))
        {
            DeclarationPart::Name
        } else {
            DeclarationPart::Type
        };
        self.instruments.leave(start, &[]);
        part
    }
}
