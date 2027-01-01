//! External public contract checks for `ryo_parser::verification`.

use instrumentation::Off;
use ryo_parser::parser::interface::{ParserServicePort, ParserSessionServicePort};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{
    BufferCapacity, BuilderCapacity, FlatTreeBuilder, ParsedTree, ParserSource, SourceSpan,
};
use ryo_parser::verification::errors::ContractError;
use ryo_parser::verification::interface::VerificationServicePort as _;
use ryo_parser::verification::types::ParserContractSamples;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Root,
    Atom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Field {
    None,
}

struct DemoStorage {
    builder: FlatTreeBuilder<Kind, Field>,
}

struct DemoParser;

struct DemoSession<'a>(&'a mut DemoStorage);

impl<'a> From<(&'a DemoParser, &'a mut DemoStorage)> for DemoSession<'a> {
    fn from((_, storage): (&'a DemoParser, &'a mut DemoStorage)) -> Self {
        Self(storage)
    }
}

impl ParserSessionServicePort<Kind, Field, ()> for DemoSession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, Kind, Field, ()>, ParseError> {
        self.reset_storage();
        let tree_svc = ryo_parser::tree::factory::new(Off);
        let text = source.as_ref();
        if text.contains('!') {
            return Err(ParseError::Syntax {
                start: 0_u32,
                end: 1_u32,
                message: "unexpected bang",
            });
        }
        let end = SourceOffset::try_from(text.len())?;
        let root = tree_svc.open_node(
            &mut self.0.builder,
            Kind::Root,
            Field::None,
            SourceOffset::ZERO,
        )?;
        if !text.is_empty() {
            let _atom = tree_svc.push_leaf(
                &mut self.0.builder,
                Kind::Atom,
                Field::None,
                SourceSpan::range(SourceOffset::ZERO, end),
            )?;
        }
        let _closed = tree_svc.close_node(&mut self.0.builder, root, end)?;
        let validated = tree_svc.finish_builder(&mut self.0.builder, source)?;
        Ok(ParsedTree {
            tree: validated.as_flat_tree(),
            extra: (),
        })
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.0.builder.retained_capacity()
    }

    fn reset_storage(&mut self) {
        let tree_svc = ryo_parser::tree::factory::new(Off);
        tree_svc.reset_builder(
            &mut self.0.builder,
            BuilderCapacity {
                nodes: BufferCapacity::from(64_usize),
                frames: BufferCapacity::from(16_usize),
            },
        );
    }
}

impl ParserServicePort for DemoParser {
    type Kind = Kind;
    type Field = Field;
    type Storage = DemoStorage;
    type Extra = ();
    type Session<'a> = DemoSession<'a>;

    fn storage(&self) -> Self::Storage {
        let tree_svc = ryo_parser::tree::factory::new(Off);
        DemoStorage {
            builder: tree_svc.empty_builder(),
        }
    }
}

#[test]
fn public_contract() {
    let service = ryo_parser::factory::new(Off, DemoParser);
    let valid = [ParserSource::from("hello")];
    let malformed = [ParserSource::from("!")];
    let samples = ParserContractSamples {
        valid_samples: &valid,
        malformed_samples: &malformed,
        deep_valid_250: ParserSource::from("ok"),
        deep_valid_1000: ParserSource::from("ok"),
        deep_unclosed_250: ParserSource::from("!"),
        deep_unclosed_1000: ParserSource::from("!"),
        huge_valid_sample: ParserSource::from("hello world"),
        small_valid_sample: ParserSource::from("a"),
        max_retained_capacity: BufferCapacity::from(80_usize),
    };
    assert_eq!(service.check_parser_invariants(&samples), Ok(()));

    let empty = ParserContractSamples {
        valid_samples: &[],
        ..samples
    };
    assert_eq!(
        service.check_parser_invariants(&empty),
        Err(ContractError::EmptyValidSamples)
    );
}
