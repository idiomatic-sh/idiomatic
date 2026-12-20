//! Implementation of `GrammarServicePort`: navigation over the parser library's concrete Go tree.

use super::interface::{GrammarAssemblyServicePort, GrammarServicePort, GrammarSpanServicePort};
use super::types::{
    ByteIndex, Concrete, GoText, GrammarForm, GrammarNode, Index, LabelEnd, Naming, NodeLink,
    NodePresence, ParentForm, Raw, RawNodes, Role,
};
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::TableOrdinal;
use std::num::NonZeroU32;
/// Navigate and assemble concrete Go trees.
#[derive(Clone, Debug)]
pub(super) struct GrammarService<I> {
    /// Worker measurement handle.
    instruments: I,
}

impl<I: Instruments> GrammarService<I> {
    /// Retain the worker's collaborators and measurement handle.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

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

/// Converts a compact 1-based node link into a 0-based `Index`.
const fn index_of(link: NodeLink) -> Index {
    Index(link.0.get() - 1_u32)
}

impl<I: Instruments> GrammarServicePort for GrammarService<I> {
    fn raw(&self, tree: &Concrete<'_>, at: Index) -> Raw {
        let place = usize::try_from(at.0).unwrap_or(usize::MAX);
        tree.nodes
            .get(place)
            .copied()
            .unwrap_or_else(|| tree.nodes.first().copied().unwrap_or(EMPTY))
    }

    fn form(&self, tree: &Concrete<'_>, at: Index) -> GrammarForm {
        self.raw(tree, at).form
    }

    fn stop(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        self.raw(tree, at).end
    }

    fn parent_form(&self, tree: &Concrete<'_>, at: Index) -> ParentForm {
        self.raw(tree, at)
            .parent
            .map(|each| self.form(tree, index_of(each)))
            .into()
    }

    fn children<'a>(
        &'a self,
        tree: &'a Concrete<'_>,
        at: Index,
    ) -> impl Iterator<Item = Index> + 'a {
        let nodes = &tree.nodes;
        let mut next = self.raw(tree, at).first.map(index_of);
        std::iter::from_fn(move || {
            let current = next.take()?;
            next = nodes
                .get(usize::try_from(current.0).unwrap_or(usize::MAX))?
                .next
                .map(index_of);
            Some(current)
        })
    }

    fn children_back<'a>(
        &'a self,
        tree: &'a Concrete<'_>,
        at: Index,
    ) -> impl Iterator<Item = Index> + 'a {
        let nodes = &tree.nodes;
        let mut next = self.raw(tree, at).last.map(index_of);
        std::iter::from_fn(move || {
            let current = next.take()?;
            next = nodes
                .get(usize::try_from(current.0).unwrap_or(usize::MAX))?
                .previous
                .map(index_of);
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

    fn named<'a>(&'a self, tree: &'a Concrete<'_>, at: Index) -> impl Iterator<Item = Index> + 'a {
        self.children(tree, at).filter(move |each| {
            let node = self.raw(tree, *each);
            node.naming == Naming::Named && node.form != GrammarForm::Comment
        })
    }

    fn field(&self, tree: &Concrete<'_>, at: Index, role: Role) -> GrammarNode {
        self.children(tree, at)
            .find(|each| self.raw(tree, *each).role == Some(role))
            .into()
    }

    fn spelled(&self, tree: &Concrete<'_>, at: Index, token: Token) -> GrammarNode {
        self.children(tree, at)
            .find(|each| {
                let node = self.raw(tree, *each);
                node.naming == Naming::Anonymous && node.form == GrammarForm::Spelled(token)
            })
            .into()
    }

    fn first(&self, tree: &Concrete<'_>, at: Index) -> GrammarNode {
        self.raw(tree, at).first.map(index_of).into()
    }

    fn next_token(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        let mut current = at;
        loop {
            match self.raw(tree, current).next.map(index_of) {
                Some(next) if self.form(tree, next) == GrammarForm::Comment => current = next,
                Some(next) => return self.start(tree, next),
                None => match self.raw(tree, current).parent.map(index_of) {
                    Some(up) => current = up,
                    None => return self.stop(tree, at),
                },
            }
        }
    }

    fn empty_label(&self, tree: &Concrete<'_>, at: Index) -> LabelEnd {
        (self.form(tree, at) == GrammarForm::Labeled && self.named(tree, at).count() == 1)
            .then(|| self.next_token(tree, at))
            .into()
    }

    fn written<'a>(&self, tree: &Concrete<'a>, at: Index) -> GoText<'a> {
        let from = usize::try_from(self.start(tree, at).0).unwrap_or(usize::MAX);
        let to = usize::try_from(self.stop(tree, at).0).unwrap_or(usize::MAX);
        GoText(tree.text.0.get(from..to).unwrap_or_default())
    }
}

/// Resolve a compact parent or sibling link in the assembled prefix.
fn linked_node(nodes: &mut [Raw], link: NodeLink) -> Option<&mut Raw> {
    nodes.get_mut(usize::try_from(index_of(link).0).unwrap_or(usize::MAX))
}

impl<I: Instruments> GrammarAssemblyServicePort for GrammarService<I> {
    fn assemble<'t>(
        &self,
        text: GoText<'t>,
        nodes: &mut RawNodes,
        records: impl Iterator<Item = Raw>,
    ) -> Concrete<'t> {
        // Preserve the published replay point for this file-wide pass.
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(GrammarAssembler.assemble)
        )));
        nodes.clear();
        for mut raw in records {
            let at = Index(TableOrdinal::from_index(nodes.len()).0);
            let link = NonZeroU32::new(at.0.saturating_add(1_u32)).map(NodeLink);
            if let Some(parent) = raw.parent.and_then(|each| linked_node(nodes, each)) {
                raw.previous = parent.last;
                parent.last = link;
                if raw.previous.is_none() {
                    parent.first = link;
                }
            }
            if let Some(before) = raw.previous.and_then(|each| linked_node(nodes, each)) {
                before.next = link;
            }
            nodes.push(raw);
        }
        let tree = Concrete {
            nodes: std::mem::take(nodes),
            text,
        };
        self.instruments.leave(mark, &[]);
        tree
    }
}

impl<I: Instruments> GrammarSpanServicePort for GrammarService<I> {
    fn start(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        self.raw(tree, at).start
    }

    fn ending(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        if let LabelEnd::Present(label) = self.empty_label(tree, at) {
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
}
