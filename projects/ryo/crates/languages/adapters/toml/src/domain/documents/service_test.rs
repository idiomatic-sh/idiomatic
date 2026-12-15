//! Unit cases for `DocumentsService`.
use super::interface::DocumentsServicePort;
use super::types::{Header, Keyness};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::{Decodings, TomlSyntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::syntax::{service as syntax, types as syntax_types};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::{
    ByteSlice, CellsService, Count, FileId, FileTrees, Instruments, Offset, Position, TreeRead,
    TreeWrite as _,
};
use ryo_replay::PointProbe;

/// The key token under test.
type Input = Kind;
/// Expected classification.
type Value = Keyness;
/// Infallible unit test.
type Failure = ();

/// Table of `documents` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("unquoted_key_is_a_key_part"),
        word: Word::Succeeds,
        input: || Kind::Token(Token::UnquotedKey),
        expect: Expect::Value(Keyness::Part),
    },
    Case {
        name: CaseName("basic_string_is_a_key_part"),
        word: Word::Succeeds,
        input: || Kind::Token(Token::BasicString),
        expect: Expect::Value(Keyness::Part),
    },
    Case {
        name: CaseName("multiline_string_is_not_a_key_part"),
        word: Word::Succeeds,
        input: || Kind::Token(Token::MlBasicString),
        expect: Expect::Value(Keyness::Other),
    },
];

/// Classify one key or collect a document's resolved entries.
fn subject(kind: Input) -> Value {
    let service = super::factory::new(
        QuietKit,
        crate::domain::file_view::factory::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            CellsService,
        ),
    );
    service.keyness(kind)
}

#[test]
fn succeeds() {
    check(
        &super::factory::new(
            QuietKit,
            crate::domain::file_view::factory::new(
                QuietKit,
                ryo_language::testing::dictionaries::factory::new(QuietKit),
                CellsService,
            ),
        ),
        QuietKit,
    );
    let point =
        PointProbe::new("ryo_toml::domain::documents::service::DocumentReader.visit_document");
    point
        .verify_once(|| {
            check(
                &super::factory::new(
                    point.worker(),
                    crate::domain::file_view::factory::new(
                        point.worker(),
                        ryo_language::testing::dictionaries::factory::new(point.worker()),
                        CellsService,
                    ),
                ),
                point.storage(),
            );
        })
        .expect("one visit");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Header refusal suppresses its own entries until the next accepted header.
fn check<I>(service: &impl DocumentsServicePort<I>, storage: I)
where
    I: Instruments,
{
    let mut file = FileTrees::empty(&ryo_language::testing::trees::factory::new(storage));
    let writer = TreeRead::writer(&mut file, Count::from(32_usize));
    let zero = Offset::from(0_u32);
    let empty = syntax::field_bits(Field::None);
    writer.enter_node(syntax_types::kind_bits(Kind::Node(Node::Toml)), empty, zero);
    writer.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Keyval)),
        empty,
        zero,
    );
    writer.leave_node(zero);
    for header in [Node::StdTable, Node::ArrayTable] {
        writer.enter_node(syntax_types::kind_bits(Kind::Node(header)), empty, zero);
        writer.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Keyval)),
            empty,
            zero,
        );
        writer.leave_node(zero);
        writer.leave_node(zero);
    }
    writer.leave_node(zero);
    let syntax = TomlSyntax {
        table: TreeRead::finished(writer).as_ref(),
        decodings: &Decodings::default(),
        file: FileId::from(0_u32),
        text: ByteSlice::from(&b""[..]),
    };
    let mut pairs = Vec::new();
    assert_eq!(
        service.keyness(Kind::Token(Token::BasicString)),
        Keyness::Part
    );
    let expected = vec![(0_u32, 1_u32), (4, 5)];
    assert_ne!(pairs, expected);
    service.visit_document(
        &syntax,
        Position::from(0_u32),
        &mut pairs,
        |_, header| match header {
            Header::Table(_) => None,
            Header::Member(at) => Some(at),
        },
        |seen, owner, at| seen.push((u32::from(owner), u32::from(at))),
    );
    assert_eq!(pairs, expected);
}
