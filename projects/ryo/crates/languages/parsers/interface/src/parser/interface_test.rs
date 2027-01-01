//! Unit tests verifying stateless `&self` `ParserServicePort` ergonomics and storage reuse.

use super::interface::{ParserServicePort, ParserSessionServicePort};
use crate::tree::errors::ParseError;
use crate::tree::factory as tree_factory;
use crate::tree::interface::TreeServicePort as _;
use crate::tree::schema::SourceOffset;
use crate::tree::types::{
    BufferCapacity, BuilderCapacity, FlatTreeBuilder, NodeCount, ParsedTree, ParserSource,
    SourceSpan,
};
use instrumentation::Off;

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
        let tree = tree_factory::new(Off);
        tree.reset_builder(
            &mut self.builder,
            BuilderCapacity {
                nodes: BufferCapacity::from(32_usize),
                frames: BufferCapacity::from(8_usize),
            },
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
        let tree_svc = tree_factory::new(Off);
        let text = source.as_ref();
        let total_end = SourceOffset::try_from(text.len())?;
        let root = tree_svc.open_node(
            &mut self.storage.builder,
            AtomKind::Doc,
            AtomField::None,
            SourceOffset::ZERO,
        )?;
        if !text.is_empty() {
            let _word = tree_svc.push_leaf(
                &mut self.storage.builder,
                AtomKind::Word,
                AtomField::None,
                SourceSpan::range(SourceOffset::ZERO, total_end),
            )?;
        }
        let _closed = tree_svc.close_node(&mut self.storage.builder, root, total_end)?;
        let tree = self.storage.builder.finish()?;
        let _validated = tree.validate(source)?;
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
            builder: FlatTreeBuilder::from(BuilderCapacity {
                nodes: BufferCapacity::from(16_usize),
                frames: BufferCapacity::from(4_usize),
            }),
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
