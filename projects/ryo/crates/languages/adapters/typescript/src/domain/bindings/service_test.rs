//! Unit cases for `BindingsService`.

use super::interface::Bindings as _;
use super::service::BindingsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::{BoundName, ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, FileTree, FrozenDictionary, Offset, Position,
    TreeWrite as _, finished, layer, writer,
};
use strum::EnumCount as _;

type Input = usize;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("single_candidate_is_unique"),
        word: Word::Succeeds,
        input: || 1_usize,
        expect: Expect::Value("unique"),
    },
    Case {
        name: CaseName("multiple_candidates_are_alternative"),
        word: Word::Succeeds,
        input: || 2_usize,
        expect: Expect::Value("alternative"),
    },
];

fn subject(count: usize) -> &'static str {
    let mut tree = FileTree::default();
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let mut builder = writer(&mut tree, kind_count);
    builder.enter_node(
        kind_bits(Kind::Node(Node::Program)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.leave_node(Offset::from(0_u32));
    let table = finished(&mut builder);
    let mut model = ReadIndexes::default();
    let decoded = TokenSpellings::default();
    let file = TypeScriptFile {
        table,
        source: ByteSlice::from(&[][..]),
        file: FileId::from(0_u32),
        model: &mut model,
        semantics: None,
        flow: None,
        patterns: None,
        decoded: &decoded,
    };
    let candidates: Vec<BoundName> = (0..count)
        .map(|idx| BoundName {
            start: Offset::from(u32::try_from(idx).unwrap_or(0_u32)),
            at: Position::from(0_u32),
            redeclares: None,
        })
        .collect();
    let mut dict = layer(&FrozenDictionary::default());
    let mut buf = WordBuffer::default();
    let mut sink = SyntaxReadingService.word_sink(&mut dict, &mut buf);
    let sym = BindingsService.certainty(&file, &mut sink, &candidates);
    let word = SyntaxReadingService.text_of(&sink, sym).map(<&str>::from);
    if word == Some("unique") {
        "unique"
    } else {
        "alternative"
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
