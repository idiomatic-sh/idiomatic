//! Read Go requirements and their mapping owners from the file tree.
use super::interface::ModuleLinesServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::literals::interface::LiteralTextServicePort;
use crate::domain::literals::types::{Unquoted, Written as LiteralText};
use crate::domain::modules::{
    constants::{QUOTES, REQUIRE_VERB},
    types::{ModuleMapping, RequiredLine, Verb},
};
use crate::domain::syntax::service::{children, kind, parent, written};
use crate::domain::syntax::types::{Kind, kind_bits};
use ryo_language::{Integer, MappingKind, Position};
use std::borrow::Cow;
/// Per-worker interpretation of go.mod words.
#[derive(Clone)]
pub(super) struct ModuleLinesService<I, L> {
    /// The current worker recorder.
    instruments: I,
    /// Decoder for the quoted subset of module words.
    literals: L,
}
/// The words of the `go.mod` element at `at`, in order: its children that are words.
fn words<'a>(tree: &'a WalkedTree<'_>, at: Position) -> impl Iterator<Item = Position> + 'a {
    children(tree, at).filter(move |each| kind(tree, *each) == Kind::Extra(Extra::ModWord))
}

impl<I: ryo_language::Instruments, L: LiteralTextServicePort> ModuleLinesService<I, L> {
    /// Retain the caller's decoder for every manifest in this worker.
    pub(super) const fn new(instruments: I, literals: L) -> Self {
        Self {
            instruments,
            literals,
        }
    }
    /// Whether the `go.mod` element at `at` starts with the verb that requires a module.
    fn verb_of(&self, tree: &WalkedTree<'_>, at: Position) -> Verb {
        if words(tree, at)
            .next()
            .is_some_and(|verb| self.word_text(tree, verb).0 == REQUIRE_VERB)
        {
            Verb::Require
        } else {
            Verb::Other
        }
    }

    /// Parse a requirement and its ordinal inside the enclosing mapping.
    fn required_at(&self, tree: &WalkedTree<'_>, at: Position) -> Option<RequiredLine> {
        if kind(tree, at) != Kind::Extra(Extra::ModLine) {
            return None;
        }
        let owner = parent(tree, at);
        let in_block = kind(tree, owner) == Kind::Extra(Extra::ModLineBlock);
        if in_block && self.verb_of(tree, owner) != Verb::Require {
            return None;
        }
        if !in_block && self.verb_of(tree, at) != Verb::Require {
            return None;
        }
        let skipped = usize::from(!in_block);
        let mut written_words = words(tree, at).skip(skipped);
        let path = written_words.next()?;
        let version = written_words.next();
        let earlier = children(tree, owner)
            .take_while(|each| *each != at)
            .filter(|each| {
                kind(tree, *each) == Kind::Extra(Extra::ModLine)
                    && (in_block || self.verb_of(tree, *each) == Verb::Require)
            })
            .count();
        Some(RequiredLine {
            path,
            version,
            owner,
            ordinal: Integer::from(i64::try_from(earlier).unwrap_or(i64::MAX)),
        })
    }
}
impl<I: ryo_language::Instruments, L: LiteralTextServicePort> ModuleLinesServicePort
    for ModuleLinesService<I, L>
{
    fn requirements<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
    ) -> impl Iterator<Item = RequiredLine> + 'a {
        let point = ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModuleLinesService.requirements)
        ));
        let mut lines = tree.table[kind_bits(Kind::Extra(Extra::ModLine))].iter();
        // Close each pull before the consumer interns symbols or writes a row.
        std::iter::from_fn(move || {
            self.instruments
                .measure(point, || lines.find_map(|at| self.required_at(tree, *at)))
        })
        .fuse()
    }
    fn word_text<'a>(&self, tree: &WalkedTree<'a>, at: Position) -> Unquoted<'a> {
        let spelled = written(tree, at).0;
        if spelled.starts_with(QUOTES) {
            self.literals
                .unquoted(LiteralText(spelled))
                .unwrap_or(Unquoted(Cow::Borrowed(spelled)))
        } else {
            Unquoted(Cow::Borrowed(spelled))
        }
    }

    fn mapping_of(&self, tree: &WalkedTree<'_>, at: Position) -> Option<ModuleMapping> {
        let found = kind(tree, at);
        if found == Kind::Extra(Extra::ModFile) {
            Some(ModuleMapping {
                kind: MappingKind::Implicit,
                owner: at,
            })
        } else if found == Kind::Extra(Extra::ModLineBlock)
            && self.verb_of(tree, at) == Verb::Require
        {
            Some(ModuleMapping {
                kind: MappingKind::Standard,
                owner: parent(tree, at),
            })
        } else {
            None
        }
    }
}
