//! Read Go requirements and their mapping owners from the file tree.

use super::interface::ModuleLinesServicePort;
use super::types::FoundModuleMapping;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::literals::interface::LiteralTextServicePort;
use crate::domain::literals::types::{Unquoted, Written as LiteralText};
use crate::domain::modules::constants::{QUOTES, REQUIRE_VERB};
use crate::domain::modules::types::{ModuleMapping, RequiredLine, Verb};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Text;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::MappingKind;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SignedCellCount;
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
    Element::from((tree.table, at))
        .children
        .iter()
        .copied()
        .filter(move |each| Kind::from((tree.table, *each)) == Kind::Extra(Extra::ModWord))
}

impl<I: Instruments, L: LiteralTextServicePort> ModuleLinesService<I, L> {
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
        if Kind::from((tree.table, at)) != Kind::Extra(Extra::ModLine) {
            return None;
        }
        let owner = Element::from((tree.table, at)).parent;
        let in_block = Kind::from((tree.table, owner)) == Kind::Extra(Extra::ModLineBlock);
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
        let earlier = Element::from((tree.table, owner))
            .children
            .iter()
            .copied()
            .take_while(|each| *each != at)
            .filter(|each| {
                Kind::from((tree.table, *each)) == Kind::Extra(Extra::ModLine)
                    && (in_block || self.verb_of(tree, *each) == Verb::Require)
            })
            .count();
        Some(RequiredLine {
            path,
            version,
            owner,
            ordinal: Integer::from(SignedCellCount::from_index(earlier).0),
        })
    }
}
impl<I: Instruments, L: LiteralTextServicePort> ModuleLinesServicePort
    for ModuleLinesService<I, L>
{
    fn requirements<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
    ) -> impl Iterator<Item = RequiredLine> + 'a {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModuleLinesService.requirements)
        ));
        let lines = tree.table[syntax_types::kind_bits(Kind::Extra(Extra::ModLine))]
            .iter()
            .filter_map(move |at| self.required_at(tree, *at));
        self.instruments.measure_pulls(point, lines)
    }
    fn word_text<'a>(&self, tree: &WalkedTree<'a>, at: Position) -> Unquoted<'a> {
        let spelled = Text::from((tree.table, tree.source, at)).0;
        if spelled.starts_with(QUOTES) {
            Option::from(self.literals.unquoted(LiteralText(spelled)))
                .unwrap_or(Unquoted(Cow::Borrowed(spelled)))
        } else {
            Unquoted(Cow::Borrowed(spelled))
        }
    }

    fn mapping_of(&self, tree: &WalkedTree<'_>, at: Position) -> FoundModuleMapping {
        let found = Kind::from((tree.table, at));
        if found == Kind::Extra(Extra::ModFile) {
            FoundModuleMapping::Present(ModuleMapping {
                kind: MappingKind::Implicit,
                owner: at,
            })
        } else if found == Kind::Extra(Extra::ModLineBlock)
            && self.verb_of(tree, at) == Verb::Require
        {
            FoundModuleMapping::Present(ModuleMapping {
                kind: MappingKind::Standard,
                owner: Element::from((tree.table, at)).parent,
            })
        } else {
            FoundModuleMapping::Absent
        }
    }
}
