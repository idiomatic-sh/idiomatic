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
    /// Interleave direct scanner children with structural children. Jump over
    /// each nested range so punctuation in a subexpression cannot affect its parent.
    fn significant<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        parent: Position,
    ) -> impl Iterator<Item = (Option<Position>, Kind)> + 'a {
        let mut children = Element::from((tree.table, parent))
            .children
            .iter()
            .copied()
            .peekable();
        let range = move |id: Position| {
            tree.lexical?
                .ranges
                .get(usize::try_from(u32::from(id)).ok()?)
                .cloned()
        };
        let mut remaining = range(parent).unwrap_or_default();
        std::iter::from_fn(move || {
            let child = children.peek().copied().and_then(range);
            if remaining.start < child.as_ref().map_or(remaining.end, |span| span.start) {
                let lexical = tree.lexical?;
                let index = remaining.next()?;
                // The insertion point counts preceding gaps omitted by the scanner.
                let kind = match lexical.illegal.binary_search(&index) {
                    Ok(_) => Token::Illegal,
                    Err(before) => lexical.tokens.get(index - before)?.kind,
                };
                return Some((None, Kind::Token(kind)));
            }
            let id = children.next()?;
            if let Some(span) = child {
                remaining.start = span.end;
            }
            Some((Some(id), Kind::from((tree.table, id))))
        })
        .filter(|(_, kind)| self.triviality(*kind) == Triviality::Significant)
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
        let parent = Element::from((tree.table, at)).parent;
        Count::from(
            self.significant(tree, parent)
                .take_while(|(id, _)| *id != Some(at))
                .filter(|(_, kind)| self.matching(wanted, *kind) == Match::Wanted)
                .count(),
        )
    }

    fn among(&self, tree: &WalkedTree<'_>, at: Position, wanted: WantedSibling) -> Count {
        let parent = Element::from((tree.table, at)).parent;
        Count::from(
            self.significant(tree, parent)
                .filter(|(_, kind)| self.matching(wanted, *kind) == Match::Wanted)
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
        self.significant(tree, Element::from((tree.table, at)).parent)
            .take_while(|(id, _)| *id != Some(at))
            .last()
            .map(|(_, kind)| kind)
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
        let Some((_, first)) = self.significant(tree, list).next() else {
            return OpeningToken::Absent;
        };
        match first {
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
