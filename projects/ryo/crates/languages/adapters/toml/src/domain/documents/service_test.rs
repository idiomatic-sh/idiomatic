//! Unit cases for `DocumentsService`.
use super::interface::DocumentsServicePort;
use super::types::{DocumentStep, Header, Keyness};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::{Decodings, TomlSyntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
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
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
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
                ryo_provider_fixtures::dictionaries(QuietKit),
                ryo_provider_fixtures::cells(QuietKit),
            ),
        ),
        QuietKit,
    );
    let point =
        PointProbe::new("ryo_toml::domain::documents::service::DocumentReader.visit_document");
    point
        .verify_calls(6, || {
            check(
                &super::factory::new(
                    point.worker(),
                    crate::domain::file_view::factory::new(
                        point.worker(),
                        ryo_provider_fixtures::dictionaries(point.worker()),
                        ryo_provider_fixtures::cells(point.worker()),
                    ),
                ),
                point.storage(),
            );
        })
        .expect("five document steps and exhaustion");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Ordered headers separate the root pair and two table-owned pairs.
fn check<I>(service: &impl DocumentsServicePort<I>, storage: I)
where
    I: Instruments,
{
    let mut file = FileTrees::empty(&ryo_provider_fixtures::trees(storage));
    let writer = TreeRead::writer(&mut file, Count::from(32_usize));
    let zero = Offset::from(0_u32);
    let empty = FieldCode::from(Field::None);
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

    assert_eq!(
        service.keyness(Kind::Token(Token::BasicString)),
        Keyness::Part
    );

    let expected = vec![
        DocumentStep::Pair(Position::from(1_u32)),
        DocumentStep::Open(Header::Table(Position::from(2_u32))),
        DocumentStep::Pair(Position::from(3_u32)),
        DocumentStep::Open(Header::Member(Position::from(4_u32))),
        DocumentStep::Pair(Position::from(5_u32)),
    ];
    assert_eq!(
        service
            .visit_document(&syntax, Position::from(0_u32))
            .collect::<Vec<_>>(),
        expected
    );
}
