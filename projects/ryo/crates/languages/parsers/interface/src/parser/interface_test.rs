//! Unit tests verifying stateless `&self` `ParserServicePort` ergonomics and storage reuse.

use super::interface::{ParserServicePort, ParserSessionServicePort};
use crate::tree::constants;
use crate::tree::errors::ParseError;
use crate::tree::schema::SourceOffset;
use crate::tree::types::{
    BufferCapacity, FlatTreeBuilder, NodeCount, ParsedTree, ParserSource, SourceSpan,
};
use crate::tree::validation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum AtomKind {
    Doc,
    Word,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum AtomField {
    None,
}

struct WordStorage {
    builder: FlatTreeBuilder<AtomKind, AtomField>,
}

impl WordStorage {
    fn retained_capacity(&self) -> BufferCapacity {
        self.builder.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.builder.reset(
            BufferCapacity::from(32_usize),
            BufferCapacity::from(8_usize),
        );
    }
}

struct StatelessWordParser;

struct WordSession<'a> {
    storage: &'a mut WordStorage,
}

impl<'a> From<(&'a StatelessWordParser, &'a mut WordStorage)> for WordSession<'a> {
    fn from((_parser, storage): (&'a StatelessWordParser, &'a mut WordStorage)) -> Self {
        Self { storage }
    }
}

impl ParserSessionServicePort<AtomKind, AtomField, ()> for WordSession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, AtomKind, AtomField, ()>, ParseError> {
        self.storage.reset_storage();
        let text = source.as_ref();
        let total_end = constants::checked_offset(text.len())?;
        let root =
            self.storage
                .builder
                .open_node(AtomKind::Doc, AtomField::None, SourceOffset::ZERO)?;
        if !text.is_empty() {
            let _word = self.storage.builder.push_leaf(
                AtomKind::Word,
                AtomField::None,
                SourceSpan::new(SourceOffset::ZERO, total_end),
            )?;
        }
        let _closed = self.storage.builder.close_node(root, total_end)?;
        let tree = self.storage.builder.finish()?;
        validation::validate_flat_tree(tree, source)?;
        Ok(ParsedTree { tree, extra: () })
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.storage.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.storage.reset_storage();
    }
}

impl ParserServicePort for StatelessWordParser {
    type Kind = AtomKind;
    type Field = AtomField;
    type Storage = WordStorage;
    type Extra = ();
    type Session<'a> = WordSession<'a>;

    fn storage(&self) -> Self::Storage {
        WordStorage {
            builder: FlatTreeBuilder::with_capacity(
                BufferCapacity::from(16_usize),
                BufferCapacity::from(4_usize),
            ),
        }
    }
}

#[test]
fn stateless_parser_reuse_succeeds() {
    let parser = StatelessWordParser;
    let mut storage = parser.storage();
    let src = ParserSource::from("hello");
    let count = {
        let mut session = WordSession::from((&parser, &mut storage));
        let Ok(parsed) = session.parse(src) else {
            assert_eq!(0_u32, 1_u32, "parse must succeed");
            return;
        };
        parsed.tree.node_count()
    };
    assert_eq!(count, NodeCount::from(2_usize), "doc + word = 2 nodes");
    storage.reset_storage();
    assert!(
        storage.retained_capacity() <= BufferCapacity::from(40_usize),
        "reset caps combined node (32) + frame (8) retained capacity"
    );
}
