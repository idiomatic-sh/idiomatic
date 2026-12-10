//! Implementation of `Grammar`: navigation over the parser library's concrete Go tree.

use ryo_language::Count;

use super::interface::Grammar;
use super::types::{
    ByteIndex, Concrete, GoText, GrammarForm, Index, Naming, NodePresence, Raw, Role,
};
use crate::domain::tokens::types::Token;

/// Stateless service implementing `Grammar`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GrammarService;

/// Fallback empty node returned if an out-of-range index is ever queried.
const EMPTY: Raw = Raw {
    form: GrammarForm::Unknown,
    role: None,
    naming: Naming::Anonymous,
    presence: NodePresence::Missing,
    start: ByteIndex(0),
    end: ByteIndex(0),
    parent: None,
    first: None,
    last: None,
    next: None,
    previous: None,
};

impl Grammar for GrammarService {
    fn raw(&self, tree: &Concrete<'_>, at: Index) -> Raw {
        tree.nodes
            .get(at.0)
            .copied()
            .unwrap_or_else(|| tree.nodes.first().copied().unwrap_or(EMPTY))
    }

    fn form(&self, tree: &Concrete<'_>, at: Index) -> GrammarForm {
        self.raw(tree, at).form
    }

    fn start(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        self.raw(tree, at).start
    }

    fn stop(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        self.raw(tree, at).end
    }

    fn parent_form(&self, tree: &Concrete<'_>, at: Index) -> Option<GrammarForm> {
        self.raw(tree, at).parent.map(|each| self.form(tree, each))
    }

    fn children<'a>(&self, tree: &'a Concrete<'_>, at: Index) -> impl Iterator<Item = Index> + 'a {
        let mut next = self.raw(tree, at).first;
        std::iter::from_fn(move || {
            let current = next?;
            next = GrammarService.raw(tree, current).next;
            Some(current)
        })
    }

    fn children_back<'a>(
        &self,
        tree: &'a Concrete<'_>,
        at: Index,
    ) -> impl Iterator<Item = Index> + 'a {
        let mut next = self.raw(tree, at).last;
        std::iter::from_fn(move || {
            let current = next?;
            next = GrammarService.raw(tree, current).previous;
            Some(current)
        })
    }

    fn child_count(&self, tree: &Concrete<'_>, at: Index) -> Count {
        Count::from(self.children(tree, at).count())
    }

    fn named_count(&self, tree: &Concrete<'_>, at: Index) -> Count {
        Count::from(
            self.children(tree, at)
                .filter(|each| self.raw(tree, *each).naming == Naming::Named)
                .count(),
        )
    }

    fn named<'a>(&self, tree: &'a Concrete<'_>, at: Index) -> impl Iterator<Item = Index> + 'a {
        self.children(tree, at).filter(move |each| {
            let node = GrammarService.raw(tree, *each);
            node.naming == Naming::Named && node.form != GrammarForm::Comment
        })
    }

    fn field(&self, tree: &Concrete<'_>, at: Index, role: Role) -> Option<Index> {
        self.children(tree, at)
            .find(|each| self.raw(tree, *each).role == Some(role))
    }

    fn spelled(&self, tree: &Concrete<'_>, at: Index, token: Token) -> Option<Index> {
        self.children(tree, at).find(|each| {
            let node = self.raw(tree, *each);
            node.naming == Naming::Anonymous && node.form == GrammarForm::Spelled(token)
        })
    }

    fn first(&self, tree: &Concrete<'_>, at: Index) -> Option<Index> {
        self.raw(tree, at).first
    }

    fn next_token(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        let mut current = at;
        loop {
            match self.raw(tree, current).next {
                Some(next) if self.form(tree, next) == GrammarForm::Comment => current = next,
                Some(next) => return self.start(tree, next),
                None => match self.raw(tree, current).parent {
                    Some(up) => current = up,
                    None => return self.stop(tree, at),
                },
            }
        }
    }

    fn empty_label(&self, tree: &Concrete<'_>, at: Index) -> Option<ByteIndex> {
        (self.form(tree, at) == GrammarForm::Labeled && self.named(tree, at).count() == 1)
            .then(|| self.next_token(tree, at))
    }

    fn ending(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        if let Some(label) = self.empty_label(tree, at) {
            return label;
        }
        let listing = self.form(tree, at) == GrammarForm::StatementList;
        for child in self.children_back(tree, at) {
            let inner = self.form(tree, child);
            if inner == GrammarForm::Comment {
                continue;
            }
            return if listing || inner == GrammarForm::StatementList {
                self.ending(tree, child)
            } else {
                self.stop(tree, at)
            };
        }
        self.stop(tree, at)
    }

    fn written<'a>(&self, tree: &Concrete<'a>, at: Index) -> GoText<'a> {
        GoText(
            tree.text
                .0
                .get(self.start(tree, at).0..self.stop(tree, at).0)
                .unwrap_or_default(),
        )
    }
}
