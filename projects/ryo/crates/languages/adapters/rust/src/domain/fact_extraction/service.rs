//! Implementation of `FactExtractionServicePort`: reads module declarations and written paths from a file's
//! element table without reparsing.
use super::constants::{EXPORTED_VISIBILITY, PATH_ATTRIBUTE, RAW_PREFIX, TEST_ATTRIBUTE};
use super::interface::FactExtractionServicePort;
use crate::domain::fact_notes::types::{
    DeclaredNote, Note, NoteFlag, NoteName, NoteOffset, NotePath, StepNote, WrittenNote,
};
use crate::domain::module_tree::constants::{CRATE, GLOB, SELF, SELF_TYPE, SUPER};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, Leaf, LexemeText};
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::DecodedText;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use std::borrow::Cow;

impl<'a> From<LexemeText<'a>> for NoteName<'a> {
    fn from(value: LexemeText<'a>) -> Self {
        Self(Cow::Borrowed(value.0))
    }
}

/// Extractor lent to walks that request per-file project notes.
#[derive(Debug)]
pub(super) struct FactExtractionService<I, E, D> {
    /// Read syntax elements from the provider's tree.
    elements: E,
    /// Decode explicit module paths.
    decoded: D,
    /// Instruments selected when linking this provider.
    instruments: I,
}

impl<I: Instruments, E: ElementReads, D: Decoded> FactExtractionService<I, E, D> {
    /// Bind element navigation and decoding for all notes produced on this worker.
    pub(super) const fn new(elements: E, decoded: D, instruments: I) -> Self {
        Self {
            elements,
            decoded,
            instruments,
        }
    }

    /// Interpret the kind returned by the same reader used for navigation.
    fn kind(&self, tree: &Tree<'_>, at: Position) -> Kind {
        syntax_types::kind_of(self.elements.kind_at(tree.elements, at))
    }
    /// Interpret the leaf flag of a discovered child.
    fn is_token(&self, tree: &Tree<'_>, at: Position) -> Leaf {
        Leaf::from(self.elements.flags_at(tree.elements, at))
    }
    /// Select the first direct child of a particular kind.
    fn child(&self, tree: &Tree<'_>, at: Position, wanted: Kind) -> Option<Position> {
        self.elements
            .children(tree.elements, at)
            .find(|each| self.kind(tree, *each) == wanted)
    }
    /// Walk toward the root, stopping at the nearest ancestor of one of the requested kinds.
    fn ancestor(&self, tree: &Tree<'_>, at: Position, wanted: &[Kind]) -> Option<Position> {
        let mut current = at;
        loop {
            let parent = self.elements.parent_at(tree.elements, current);
            if parent == current {
                return None;
            }
            if wanted.contains(&self.kind(tree, parent)) {
                return Some(parent);
            }
            current = parent;
        }
    }
    /// The name a `NAME` or `NAME_REF` at `at` holds, stripping raw identifier prefix `r#`.
    fn first_token<'a>(&self, tree: &Tree<'a>, at: Position) -> Option<LexemeText<'a>> {
        self.elements
            .children(tree.elements, at)
            .find(|each| self.is_token(tree, *each) == Leaf::Token)
            .map(|each| self.written_text(tree, each))
            .map(|text| LexemeText(text.0.strip_prefix(RAW_PREFIX).unwrap_or(text.0)))
    }

    /// Every `mod` declaration among the children of `node`, in source order.
    fn declarations<'a>(
        &self,
        tree: &Tree<'a>,
        node: Position,
        around: &mut Vec<StepNote<'a>>,
        declared: &mut Vec<DeclaredNote<'a>>,
    ) {
        for item in self.elements.children(tree.elements, node) {
            if self.kind(tree, item) != Kind::Node(Node::Module) {
                continue;
            }
            let Some(name) = self
                .child(tree, item, Kind::Node(Node::Name))
                .and_then(|each| self.first_token(tree, each))
            else {
                continue;
            };
            let path = self.path_attribute(tree, item);
            let list = self.child(tree, item, Kind::Node(Node::ItemList));
            declared.push(DeclaredNote {
                around: around.clone(),
                name: NoteName(Cow::Borrowed(name.0)),
                inline: NoteFlag(list.is_some()),
                path: path.clone(),
                test_only: self.test_attribute(tree, item),
                exported: NoteFlag(
                    self.child(tree, item, Kind::Node(Node::Visibility))
                        .is_some_and(|visibility| {
                            self.spelled(tree, visibility).0 == EXPORTED_VISIBILITY
                        }),
                ),
            });
            if let Some(list) = list {
                let depth = around.len();
                around.push(StepNote {
                    name: NoteName(Cow::Borrowed(name.0)),
                    path,
                });
                self.declarations(tree, list, around, declared);
                around.truncate(depth);
            }
        }
    }

    /// Whether `item` carries `#[cfg(test)]`, its whitespace left out.
    fn test_attribute(&self, tree: &Tree<'_>, item: Position) -> NoteFlag {
        NoteFlag(
            self.elements
                .children(tree.elements, item)
                .filter(|each| self.kind(tree, *each) == Kind::Node(Node::Attr))
                .any(|attr| self.spelled(tree, attr).0 == TEST_ATTRIBUTE),
        )
    }

    /// The value of `item`'s `#[path = "..."]`, when it has one.
    fn path_attribute(&self, tree: &Tree<'_>, item: Position) -> Option<NotePath> {
        self.elements
            .children(tree.elements, item)
            .filter(|each| self.kind(tree, *each) == Kind::Node(Node::Attr))
            .find_map(|attr| {
                let meta = self.child(tree, attr, Kind::Node(Node::KeyValueMeta))?;
                if self
                    .written_text(tree, self.child(tree, meta, Kind::Node(Node::Path))?)
                    .0
                    != PATH_ATTRIBUTE
                {
                    return None;
                }
                let literal = self.child(tree, meta, Kind::Node(Node::Literal))?;
                let text = self
                    .elements
                    .children(tree.elements, literal)
                    .find(|each| self.kind(tree, *each) == Kind::Token(Token::String))?;
                match self.decoded.decoded_at(tree.elements, text) {
                    DecodedText::Text(value) => Some(NotePath(<&str>::from(value).to_owned())),
                    DecodedText::Unrecorded | DecodedText::NotUtf8 => None,
                }
            })
    }

    /// Every `use` target and every outermost path of two segments or more in the file.
    fn written_paths<'a>(&self, tree: &Tree<'a>, out: &mut Vec<WrittenNote<'a>>) {
        let (use_bits, path_bits) = (
            syntax_types::kind_bits(Kind::Node(Node::Use)),
            syntax_types::kind_bits(Kind::Node(Node::Path)),
        );
        let mut prefix: Vec<LexemeText<'a>> = Vec::new();
        for node in self.elements.positions(tree.elements) {
            let bits = self.elements.kind_at(tree.elements, node);
            if bits == use_bits {
                if let Some(use_tree) = self.child(tree, node, Kind::Node(Node::UseTree)) {
                    prefix.clear();
                    self.flatten(tree, use_tree, &mut prefix, node, out);
                }
                continue;
            }
            if bits != path_bits
                || self.kind(tree, self.elements.parent_at(tree.elements, node))
                    == Kind::Node(Node::Path)
            {
                continue;
            }
            let mut segments: Vec<NoteName<'a>> = Vec::new();
            self.segments_of(tree, node, &mut segments);
            if segments.len() < 2
                || self
                    .ancestor(tree, node, &[Kind::Node(Node::UseTree)])
                    .is_some()
            {
                continue;
            }
            out.push(WrittenNote {
                segments,
                enclosing: self.enclosing_of(tree, node),
                start: NoteOffset(u32::from(self.elements.start_at(tree.elements, node))),
                end: NoteOffset(u32::from(self.elements.end_at(tree.elements, node))),
                text: self.spelled(tree, node),
                bound: None,
                scope: None,
            });
        }
    }

    /// The names of the inline `mod name { ... }` blocks around `node`, outermost first.
    fn enclosing_of<'a>(&self, tree: &Tree<'a>, node: Position) -> Vec<NoteName<'a>> {
        let mut names = Vec::new();
        let mut current = node;
        while let Some(module) = self.ancestor(tree, current, &[Kind::Node(Node::Module)]) {
            if self
                .child(tree, module, Kind::Node(Node::ItemList))
                .is_some()
                && let Some(name) = self.child(tree, module, Kind::Node(Node::Name))
                && let Some(token) = self.first_token(tree, name)
            {
                names.push(NoteName(Cow::Borrowed(token.0)));
            }
            current = module;
        }
        names.reverse();
        names
    }

    /// Adds each leaf of `use_tree`, under the segments `prefix` its groups write.
    fn flatten<'a>(
        &self,
        tree: &Tree<'a>,
        use_tree: Position,
        prefix: &mut Vec<LexemeText<'a>>,
        use_node: Position,
        out: &mut Vec<WrittenNote<'a>>,
    ) {
        let before = prefix.len();
        if let Some(path) = self.child(tree, use_tree, Kind::Node(Node::Path)) {
            self.segments_of(tree, path, prefix);
            if before != 0 && matches!(prefix.get(before..), Some([only]) if only.0 == SELF) {
                prefix.truncate(before);
            }
        }
        if let Some(list) = self.child(tree, use_tree, Kind::Node(Node::UseTreeList)) {
            for each in self
                .elements
                .children(tree.elements, list)
                .filter(|each| self.kind(tree, *each) == Kind::Node(Node::UseTree))
            {
                self.flatten(tree, each, prefix, use_node, out);
            }
            prefix.truncate(before);
            return;
        }
        let glob = self.elements.children(tree.elements, use_tree).any(|each| {
            (self.is_token(tree, each) == Leaf::Token)
                && self.kind(tree, each) == Kind::Token(Token::Star)
        });
        if !prefix.is_empty() || glob {
            let mut segments: Vec<NoteName<'a>> = prefix
                .iter()
                .map(|segment| NoteName(Cow::Borrowed(segment.0)))
                .collect();
            if glob {
                segments.push(NoteName(Cow::Borrowed(GLOB)));
            }
            let bound = match self.child(tree, use_tree, Kind::Node(Node::Rename)) {
                Some(rename) => self
                    .child(tree, rename, Kind::Node(Node::Name))
                    .and_then(|name| self.first_token(tree, name))
                    .map(|name| NoteName(Cow::Borrowed(name.0))),
                None if glob => None,
                None => prefix.last().map(|last| NoteName(Cow::Borrowed(last.0))),
            };
            out.push(WrittenNote {
                segments,
                enclosing: self.enclosing_of(tree, use_node),
                start: NoteOffset(u32::from(self.elements.start_at(tree.elements, use_tree))),
                end: NoteOffset(u32::from(self.elements.end_at(tree.elements, use_tree))),
                text: self.spelled(tree, use_tree),
                bound,
                scope: self.scope_of(tree, use_node),
            });
        }
        prefix.truncate(before);
    }

    /// Appends the segments of the path at `path`, qualifiers first.
    fn segments_of<'a, N>(&self, tree: &Tree<'a>, path: Position, segments: &mut Vec<N>)
    where
        N: From<LexemeText<'a>>,
    {
        for part in self.elements.children(tree.elements, path) {
            let part_kind = self.kind(tree, part);
            if part_kind == Kind::Node(Node::Path) {
                self.segments_of(tree, part, segments);
                continue;
            }
            if part_kind == Kind::Node(Node::PathSegment)
                && let Some(segment) = self.segment_of(tree, part)
            {
                segments.push(N::from(segment));
            }
        }
    }

    /// The name a path segment writes; none for `<T as Trait>`.
    fn segment_of<'a>(&self, tree: &Tree<'a>, segment: Position) -> Option<LexemeText<'a>> {
        if let Some(name) = self.child(tree, segment, Kind::Node(Node::NameRef)) {
            return self.first_token(tree, name);
        }
        self.elements
            .children(tree.elements, segment)
            .find(|each| {
                (self.is_token(tree, *each) == Leaf::Token)
                    && matches!(
                        self.kind(tree, *each),
                        Kind::Token(
                            Token::SelfTypeKw | Token::SelfKw | Token::SuperKw | Token::CrateKw
                        )
                    )
            })
            .map(|each| self.written_text(tree, each))
            .filter(|text| [CRATE, SELF, SUPER, SELF_TYPE].contains(&text.0))
    }
    /// The text of the element at `at`, as the file wrote it.
    fn written_text<'a>(&self, tree: &Tree<'a>, at: Position) -> LexemeText<'a> {
        LexemeText(<&str>::from(NameText::from(SymbolText::from((
            tree.source,
            self.elements.start_at(tree.elements, at),
            self.elements.end_at(tree.elements, at),
        )))))
    }

    /// The text of the element at `at` as the file wrote it, its whitespace left out.
    fn spelled<'a>(&self, tree: &Tree<'a>, at: Position) -> NoteName<'a> {
        let text = self.written_text(tree, at).0;
        if text.contains(char::is_whitespace) {
            NoteName(Cow::Owned(text.split_whitespace().collect()))
        } else {
            NoteName(Cow::Borrowed(text))
        }
    }

    /// The span of the innermost block of statements or inline module around `node`.
    fn scope_of(&self, tree: &Tree<'_>, node: Position) -> Option<ByteSpan> {
        let scope = self.ancestor(
            tree,
            node,
            &[Kind::Node(Node::StmtList), Kind::Node(Node::ItemList)],
        )?;
        Some(ByteSpan {
            start: self.elements.start_at(tree.elements, scope),
            end: self.elements.end_at(tree.elements, scope),
        })
    }
}

impl<I: Instruments, E: ElementReads, D: Decoded> FactExtractionServicePort
    for FactExtractionService<I, E, D>
{
    fn note_of<'a>(&self, tree: &Tree<'a>) -> Note<'a> {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            // Stable measurement name retained across the provider migration.
            stringify!(NoteExtractor.note_of)
        )));
        let mut note = Note {
            clean: NoteFlag(usize::from(self.elements.diagnostic_count(tree.elements)) == 0),
            declared: Vec::new(),
            written: Vec::new(),
        };
        if self.elements.positions(tree.elements).next().is_some() {
            self.declarations(
                tree,
                Position::from(0_u32),
                &mut Vec::new(),
                &mut note.declared,
            );
            self.written_paths(tree, &mut note.written);
        }
        self.instruments.leave(start, &[]);
        note
    }
}
