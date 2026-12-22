//! Tests for `RolesService`.

use super::interface::RolesServicePort;
use super::types::AstField;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as _;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_replay::PointProbe;
use strum::IntoEnumIterator as _;
type Input = AstField;
type Value = (u16, &'static str);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("none_role_is_code_zero"),
        word: Word::Succeeds,
        input: || AstField::None,
        expect: Expect::Value((0, "none")),
    },
    Case {
        name: CaseName("type_params_role_is_kebab_case"),
        word: Word::Succeeds,
        input: || AstField::TypeParams,
        expect: Expect::Value((70, "type-params")),
    },
    Case {
        name: CaseName("field_y_is_last_role"),
        word: Word::Succeeds,
        input: || AstField::FieldY,
        expect: Expect::Value((74, "y")),
    },
];

fn subject(field: Input) -> Value {
    let service = super::factory::new(QuietKit, crate::domain::siblings::factory::new(QuietKit));
    let code = u16::from(service.field_bits(field));
    let name = <&'static str>::from(service.field_name(field));
    (code, name)
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::domain::siblings::factory::new(QuietKit),
    ));
    let service = super::factory::new(QuietKit, crate::domain::siblings::factory::new(QuietKit));
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::siblings::service::DeclarationReader.name_or_type"
    ));
    point
        .verify_once(|| {
            check(&super::factory::new(
                QuietKit,
                crate::domain::siblings::factory::new(point.worker()),
            ));
        })
        .expect("roles consult the supplied sibling reader");
    let names = service.vocabulary();
    assert_eq!(
        names,
        crate::fixtures::contracts::walk().vocabulary().fields
    );
    assert_eq!(names.0.len(), AstField::iter().count());
    for field in AstField::iter() {
        let code = usize::from(u16::from(service.field_bits(field)));
        assert_eq!(names.0.get(code).copied(), Some(service.field_name(field)));
    }
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl RolesServicePort) {
    assert_eq!(
        service.field_bits(AstField::TypeParams),
        FieldCode::from(70_u16)
    );
    assert_eq!(
        service.field_name(AstField::TypeParams),
        NameText::from("type-params")
    );
    let expected = FieldNames(
        AstField::iter()
            .map(|role| NameText::from(<&'static str>::from(role)))
            .collect(),
    );
    assert_eq!(service.vocabulary(), expected);
    let mut target = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(
        &mut target,
        Count::from(crate::domain::syntax::types::kinds().count()),
    );
    let out = &mut *builder;
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::ValueSpec)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Ident)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.leave_node(Offset::from(1_u32));
    out.leave_node(Offset::from(1_u32));
    let mut fields = builder.take_fields();
    let view = WalkedTree {
        lexical: None,
        table: builder.as_ref(),
        source: ByteSlice::from(b"x".as_slice()),
        file: FileId::from(7_u32),
    };
    for size in [1, 3] {
        let untouched = vec![FieldCode::from(9_u16); size];
        let mut wrong = untouched.clone();
        assert_eq!(service.classify(&view, &mut wrong), Count::from(0_usize));
        assert_eq!(wrong, untouched);
    }
    assert_eq!(
        service.classify(
            &WalkedTree {
                lexical: None,
                table: builder.as_ref(),
                source: ByteSlice::from(b"x".as_slice()),
                file: FileId::from(7_u32)
            },
            &mut fields.0
        ),
        Count::from(2_usize)
    );
    builder.publish_fields(fields);
    let finished = TreeRead::finished(builder);
    let name = FieldCode::from(44_u16);
    assert_eq!(finished.field_of(Position::from(1_u32)), name);
    assert_eq!(&finished.as_ref()[name], &[Position::from(1_u32)]);
}
