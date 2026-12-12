//! Implementation of `FactExtraction`: reads module declarations and written paths from a file's
//! element table without reparsing.

use super::constants::{EXPORTED_VISIBILITY, PATH_ATTRIBUTE, RAW_PREFIX, TEST_ATTRIBUTE};
use super::interface::{ExtractNote, FactExtraction};
use super::types::NoteExtractor;
use crate::domain::fact_notes::types::{
    DeclaredNote, Note, NoteFlag, NoteName, NoteOffset, NotePath, StepNote, WrittenNote,
};
use crate::domain::module_tree::constants::{CRATE, GLOB, SELF, SELF_TYPE, SUPER};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{
    ancestors, child, end, is_token, kind, kind_bits, parent, start,
};
use crate::domain::syntax::types::{Kind, Leaf, LexemeText};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Decoded as _, DecodedService, DecodedText, ElementReads as _, ElementReadsService,
    Flag, Position, Tree,
};
use std::borrow::Cow;

/// Stateless service implementing `FactExtraction`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FactExtractionService;

impl<I: ryo_language::Instruments> ExtractNote for NoteExtractor<I> {
    fn note_of<'a>(&self, tree: &Tree<'a>) -> Note<'a> {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NoteExtractor.note_of)
            )));
        let mut note = Note {
            clean: NoteFlag(usize::from(ElementReadsService.diagnostic_count(tree.elements)) == 0),
            declared: Vec::new(),
            written: Vec::new(),
        };
        if ElementReadsService
            .positions(tree.elements)
            .next()
            .is_some()
        {
            declarations(
                tree,
                Position::from(0_u32),
                &mut Vec::new(),
                &mut note.declared,
            );
            written_paths(tree, &mut note.written);
        }
        self.instruments.leave(start, &[]);
        note
    }
}

impl FactExtraction for FactExtractionService {
    type Extractor<I: ryo_language::Instruments> = NoteExtractor<I>;

    fn extractor<I>(&self, instruments: I) -> Self::Extractor<I>
    where
        I: ryo_language::Instruments,
    {
        NoteExtractor { instruments }
    }

    fn specifier(&self, tree: &Tree<'_>, at: Position) -> Flag {
        let meta = parent(tree, at);
        let loads = kind(tree, meta) == Kind::Node(Node::KeyValueMeta)
            && child(tree, meta, Kind::Node(Node::Path))
                .is_some_and(|path| written_text(tree, path).0 == PATH_ATTRIBUTE);
        if loads { Flag::Raised } else { Flag::Lowered }
    }
}

/// The text of the element at `at`, as the file wrote it.
fn written_text<'a>(tree: &Tree<'a>, at: Position) -> LexemeText<'a> {
    let (from, to) = (u32::from(start(tree, at)), u32::from(end(tree, at)));
    let source: &[u8] = tree.source.into();
    LexemeText(
        source
            .get(
                usize::try_from(from).unwrap_or(usize::MAX)
                    ..usize::try_from(to).unwrap_or(usize::MAX),
            )
            .map(|bytes| std::str::from_utf8(bytes).unwrap_or_default())
            .unwrap_or_default(),
    )
}

/// The text of the element at `at` as the file wrote it, its whitespace left out.
fn spelled<'a>(tree: &Tree<'a>, at: Position) -> NoteName<'a> {
    let text = written_text(tree, at).0;
    if text.contains(char::is_whitespace) {
        NoteName(Cow::Owned(text.split_whitespace().collect()))
    } else {
        NoteName(Cow::Borrowed(text))
    }
}

/// The name a `NAME` or `NAME_REF` at `at` holds, stripping raw identifier prefix `r#`.
fn first_token<'a>(tree: &Tree<'a>, at: Position) -> Option<LexemeText<'a>> {
    ElementReadsService
        .children(tree.elements, at)
        .find(|each| is_token(tree, *each) == Leaf::Token)
        .map(|each| written_text(tree, each))
        .map(|text| LexemeText(text.0.strip_prefix(RAW_PREFIX).unwrap_or(text.0)))
}

/// Every `mod` declaration among the children of `node`, in source order.
fn declarations<'a>(
    tree: &Tree<'a>,
    node: Position,
    around: &mut Vec<StepNote<'a>>,
    declared: &mut Vec<DeclaredNote<'a>>,
) {
    for item in ElementReadsService.children(tree.elements, node) {
        if kind(tree, item) != Kind::Node(Node::Module) {
            continue;
        }
        let Some(name) =
            child(tree, item, Kind::Node(Node::Name)).and_then(|each| first_token(tree, each))
        else {
            continue;
        };
        let path = path_attribute(tree, item);
        let list = child(tree, item, Kind::Node(Node::ItemList));
        declared.push(DeclaredNote {
            around: around.clone(),
            name: NoteName(Cow::Borrowed(name.0)),
            inline: NoteFlag(list.is_some()),
            path: path.clone(),
            test_only: test_attribute(tree, item),
            exported: NoteFlag(
                child(tree, item, Kind::Node(Node::Visibility))
                    .is_some_and(|visibility| spelled(tree, visibility).0 == EXPORTED_VISIBILITY),
            ),
        });
        if let Some(list) = list {
            let depth = around.len();
            around.push(StepNote {
                name: NoteName(Cow::Borrowed(name.0)),
                path,
            });
            declarations(tree, list, around, declared);
            around.truncate(depth);
        }
    }
}

/// Whether `item` carries `#[cfg(test)]`, its whitespace left out.
fn test_attribute(tree: &Tree<'_>, item: Position) -> NoteFlag {
    NoteFlag(
        ElementReadsService
            .children(tree.elements, item)
            .filter(|each| kind(tree, *each) == Kind::Node(Node::Attr))
            .any(|attr| spelled(tree, attr).0 == TEST_ATTRIBUTE),
    )
}

/// The value of `item`'s `#[path = "..."]`, when it has one.
fn path_attribute(tree: &Tree<'_>, item: Position) -> Option<NotePath> {
    ElementReadsService
        .children(tree.elements, item)
        .filter(|each| kind(tree, *each) == Kind::Node(Node::Attr))
        .find_map(|attr| {
            let meta = child(tree, attr, Kind::Node(Node::KeyValueMeta))?;
            if written_text(tree, child(tree, meta, Kind::Node(Node::Path))?).0 != PATH_ATTRIBUTE {
                return None;
            }
            let literal = child(tree, meta, Kind::Node(Node::Literal))?;
            let text = ElementReadsService
                .children(tree.elements, literal)
                .find(|each| kind(tree, *each) == Kind::Token(Token::String))?;
            match DecodedService.decoded_at(tree.elements, text) {
                DecodedText::Text(value) => Some(NotePath(<&str>::from(value).to_owned())),
                DecodedText::Unrecorded | DecodedText::NotUtf8 => None,
            }
        })
}

/// Every `use` target and every outermost path of two segments or more in the file.
fn written_paths<'a>(tree: &Tree<'a>, out: &mut Vec<WrittenNote<'a>>) {
    let (use_bits, path_bits) = (
        kind_bits(Kind::Node(Node::Use)),
        kind_bits(Kind::Node(Node::Path)),
    );
    let mut prefix: Vec<LexemeText<'a>> = Vec::new();
    for node in ElementReadsService.positions(tree.elements) {
        let bits = ElementReadsService.kind_at(tree.elements, node);
        if bits == use_bits {
            if let Some(use_tree) = child(tree, node, Kind::Node(Node::UseTree)) {
                prefix.clear();
                flatten(tree, use_tree, &mut prefix, node, out);
            }
            continue;
        }
        if bits != path_bits || kind(tree, parent(tree, node)) == Kind::Node(Node::Path) {
            continue;
        }
        let mut segments: Vec<NoteName<'a>> = Vec::new();
        segments_of(tree, node, &mut |segment| {
            segments.push(NoteName(Cow::Borrowed(segment.0)));
        });
        if segments.len() < 2
            || ancestors(tree, node).any(|each| kind(tree, each) == Kind::Node(Node::UseTree))
        {
            continue;
        }
        out.push(WrittenNote {
            segments,
            enclosing: enclosing_of(tree, node),
            start: NoteOffset(u32::from(start(tree, node))),
            end: NoteOffset(u32::from(end(tree, node))),
            text: spelled(tree, node),
            bound: None,
            scope: None,
        });
    }
}

/// The names of the inline `mod name { ... }` blocks around `node`, outermost first.
fn enclosing_of<'a>(tree: &Tree<'a>, node: Position) -> Vec<NoteName<'a>> {
    let blocks = |each: &Position| {
        kind(tree, *each) == Kind::Node(Node::Module)
            && child(tree, *each, Kind::Node(Node::ItemList)).is_some()
    };
    let name_of = |each: Position| {
        let name = child(tree, each, Kind::Node(Node::Name))?;
        first_token(tree, name)
    };
    let around: Vec<Position> = ancestors(tree, node).filter(blocks).collect();
    around
        .iter()
        .rev()
        .filter_map(|each| name_of(*each))
        .map(|name| NoteName(Cow::Borrowed(name.0)))
        .collect()
}

/// The span of the innermost block of statements or inline module around `node`.
fn scope_of(tree: &Tree<'_>, node: Position) -> Option<ByteSpan> {
    let scope = ancestors(tree, node).find(|each| {
        matches!(
            kind(tree, *each),
            Kind::Node(Node::StmtList | Node::ItemList)
        )
    })?;
    Some(ByteSpan {
        start: start(tree, scope),
        end: end(tree, scope),
    })
}

/// Adds each leaf of `use_tree`, under the segments `prefix` its groups write.
fn flatten<'a>(
    tree: &Tree<'a>,
    use_tree: Position,
    prefix: &mut Vec<LexemeText<'a>>,
    use_node: Position,
    out: &mut Vec<WrittenNote<'a>>,
) {
    let before = prefix.len();
    if let Some(path) = child(tree, use_tree, Kind::Node(Node::Path)) {
        let mut local: Vec<LexemeText<'_>> = Vec::new();
        segments_of(tree, path, &mut |segment| local.push(segment));
        let names_prefix = matches!(local.as_slice(), [only] if only.0 == SELF) && before != 0;
        if !names_prefix {
            prefix.extend(local);
        }
    }
    if let Some(list) = child(tree, use_tree, Kind::Node(Node::UseTreeList)) {
        for each in ElementReadsService
            .children(tree.elements, list)
            .filter(|each| kind(tree, *each) == Kind::Node(Node::UseTree))
        {
            flatten(tree, each, prefix, use_node, out);
        }
        prefix.truncate(before);
        return;
    }
    let glob = ElementReadsService
        .children(tree.elements, use_tree)
        .any(|each| {
            (is_token(tree, each) == Leaf::Token) && kind(tree, each) == Kind::Token(Token::Star)
        });
    if !prefix.is_empty() || glob {
        let mut segments: Vec<NoteName<'a>> = prefix
            .iter()
            .map(|segment| NoteName(Cow::Borrowed(segment.0)))
            .collect();
        if glob {
            segments.push(NoteName(Cow::Borrowed(GLOB)));
        }
        let bound = match child(tree, use_tree, Kind::Node(Node::Rename)) {
            Some(rename) => child(tree, rename, Kind::Node(Node::Name))
                .and_then(|name| first_token(tree, name))
                .map(|name| NoteName(Cow::Borrowed(name.0))),
            None if glob => None,
            None => prefix.last().map(|last| NoteName(Cow::Borrowed(last.0))),
        };
        out.push(WrittenNote {
            segments,
            enclosing: enclosing_of(tree, use_node),
            start: NoteOffset(u32::from(start(tree, use_tree))),
            end: NoteOffset(u32::from(end(tree, use_tree))),
            text: spelled(tree, use_tree),
            bound,
            scope: scope_of(tree, use_node),
        });
    }
    prefix.truncate(before);
}

/// Calls `each` with the segments of the path at `path`, qualifiers first.
fn segments_of<'a>(tree: &Tree<'a>, path: Position, each: &mut impl FnMut(LexemeText<'a>)) {
    for part in ElementReadsService.children(tree.elements, path) {
        let part_kind = kind(tree, part);
        if part_kind == Kind::Node(Node::Path) {
            segments_of(tree, part, each);
            continue;
        }
        if part_kind == Kind::Node(Node::PathSegment)
            && let Some(segment) = segment_of(tree, part)
        {
            each(segment);
        }
    }
}

/// The name a path segment writes; none for `<T as Trait>`.
fn segment_of<'a>(tree: &Tree<'a>, segment: Position) -> Option<LexemeText<'a>> {
    if let Some(name) = child(tree, segment, Kind::Node(Node::NameRef)) {
        return first_token(tree, name);
    }
    ElementReadsService
        .children(tree.elements, segment)
        .find(|each| {
            (is_token(tree, *each) == Leaf::Token)
                && matches!(
                    kind(tree, *each),
                    Kind::Token(
                        Token::SelfTypeKw | Token::SelfKw | Token::SuperKw | Token::CrateKw
                    )
                )
        })
        .map(|each| written_text(tree, each))
        .filter(|text| [CRATE, SELF, SUPER, SELF_TYPE].contains(&text.0))
}
