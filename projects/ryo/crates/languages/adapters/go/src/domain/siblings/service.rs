//! Implementation of `Siblings`.

use super::interface::Siblings;
use super::types::{
    DeclarationPart, DeclarationReader, Match, Standing, Triviality, WantedSibling,
};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::syntax::service::{children, is_token, kind, parent};
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::{Count, Position};

/// Stateless service implementing `Siblings`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SiblingsService;

impl Siblings for SiblingsService {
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
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        children(tree, parent(tree, at)).filter(move |each| {
            SiblingsService.triviality(kind(tree, *each)) == Triviality::Significant
        })
    }

    fn before(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        wanted: WantedSibling,
    ) -> Count {
        Count::from(
            self.siblings(tree, at)
                .take_while(|each| *each != at)
                .filter(|each| self.matching(wanted, kind(tree, *each)) == Match::Wanted)
                .count(),
        )
    }

    fn among(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
        wanted: WantedSibling,
    ) -> Count {
        Count::from(
            self.siblings(tree, at)
                .filter(|each| self.matching(wanted, kind(tree, *each)) == Match::Wanted)
                .count(),
        )
    }

    fn nodes_after(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Count {
        Count::from(
            self.siblings(tree, at)
                .skip_while(|each| *each != at)
                .skip(1)
                .filter(|each| is_token(tree, *each) == Leaf::Node)
                .count(),
        )
    }

    fn previous(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Kind> {
        self.siblings(tree, at)
            .take_while(|each| *each != at)
            .last()
            .map(|each| kind(tree, each))
    }

    fn first(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Standing {
        if self.siblings(tree, at).next() == Some(at) {
            Standing::Edge
        } else {
            Standing::Inside
        }
    }

    fn last(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Standing {
        if self.siblings(tree, at).last() == Some(at) {
            Standing::Edge
        } else {
            Standing::Inside
        }
    }

    fn opening(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Token> {
        let first = children(tree, list)
            .find(|each| self.triviality(kind(tree, *each)) == Triviality::Significant)?;
        match kind(tree, first) {
            Kind::Token(spelled @ (Token::Lparen | Token::Lbrace | Token::Lbrack)) => Some(spelled),
            Kind::Token(_) | Kind::Node(_) | Kind::Extra(_) => None,
        }
    }
}

impl<I: ryo_language::Instruments, S: Siblings> DeclarationReader<I, S> {
    /// Bind sibling navigation and measurement before classification begins.
    pub(crate) const fn new(instruments: I, siblings: S) -> Self {
        Self {
            instruments,
            siblings,
        }
    }
}

impl<I: ryo_language::Instruments, S: Siblings> super::interface::ReadDeclarations
    for DeclarationReader<I, S>
{
    fn name_or_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> DeclarationPart {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DeclarationReader.name_or_type)
            )));
        let part = if usize::from(self.siblings.before(tree, at, WantedSibling::Node)) == 0
            || self.siblings.previous(tree, at) == Some(Kind::Token(Token::Comma))
        {
            DeclarationPart::Name
        } else {
            DeclarationPart::Type
        };
        self.instruments.leave(start, &[]);
        part
    }
}
