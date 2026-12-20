//! Unit cases for `ResolutionsService`.
use super::interface::ResolutionsServicePort;
use super::interface::ResolvesRowsServicePort as _;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::ResolvesRow;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use strum::EnumCount as _;

type Input = ();
type Value = Option<u32>;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("type_reference_with_identifier_child_returns_plain_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(Some(2_u32)),
}];

fn subject(service: &impl ResolutionsServicePort, (): ()) -> Option<u32> {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let builder = TreeRead::writer(&mut tree, kind_count);
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Program)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::TSTypeReference)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Identifier)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.leave_node(Offset::from(1_u32));
    builder.leave_node(Offset::from(1_u32));
    builder.leave_node(Offset::from(1_u32));
    let table = TreeRead::finished(builder).as_ref();
    let mut model = ReadIndexes::default();
    let decoded = TokenSpellings::default();
    let file = TypeScriptFile {
        table,
        source: ByteSlice::from(&b"T"[..]),
        file: FileId::from(0_u32),
        model: &mut model,
        semantics: None,
        flow: None,
        patterns: None,
        decoded: &decoded,
    };
    Option::<Position>::from(service.plain_type_name(&file, Position::from(1_u32))).map(u32::from)
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    let scopes =
        crate::domain::scopes::factory::new(QuietKit, views.clone(), syntax.clone(), names.clone());
    let bindings =
        crate::domain::bindings::factory::new(QuietKit, syntax.clone(), names.clone(), scopes);
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        names.clone(),
        bindings.clone(),
    ));
    let service = super::factory::new(QuietKit, views, syntax, names, bindings);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Resolve a class through a distinct type alias holder.
fn check<Provider>(service: &Provider)
where
    Provider: ResolutionsServicePort,
{
    let (mut tree, semantics) = fixture::linked_type();
    let mut input = tree.file();
    input.semantics = Some(&semantics);
    let mut words = fixture::dictionary(QuietKit, &["X"]);
    assert_eq!(
        service.plain_type_name(&input, 5_u32.into()),
        super::types::PlainTypeName::Present(6_u32.into())
    );
    assert_eq!(service.holder(&input, 5_u32.into()), 3_u64.into());
    let mut resolves_out = fixture::rows([]);
    let resolves_expected = fixture::rows([ResolvesRow {
        file: 0_u32.into(),
        occurrence: 5_u64.into(),
        owner: 3_u64.into(),
        name: 0_u32.into(),
        definition: 1_u64.into(),
        span: fixture::span(20, 21),
    }]);
    assert_ne!(resolves_out, resolves_expected);
    Provider::ResolvesRows::from((service, &mut resolves_out)).resolves_rows(&input, &mut words);
    assert_eq!(resolves_out, resolves_expected);
}
