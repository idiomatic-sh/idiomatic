//! Tests for `RolesService`.

use super::interface::{ClassifyRoles, RolesServicePort};
use super::types::AstField;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::{nodes::types::Node, syntax::types::Kind};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading::{position, tree_of, walked};
use ryo_language::Fillers as _;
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
    let point = ryo_replay::PointProbe::new(concat!(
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
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &(impl RolesServicePort + ClassifyRoles)) {
    use crate::domain::syntax::interface::Output as _;
    use ryo_language::{ByteSlice, Count, FieldCode, NameText, Offset, Position, TreeRead as _};
    let source = b"package p\nfunc f(a, b int) {}\n";
    let table = tree_of(source);
    let tree = walked(&table, source);
    let node = |kind, i| position(&tree, Kind::Node(kind), i);
    let field = node(Node::Field, 0);
    assert_eq!(service.field_type(&tree, field), Some(node(Node::Ident, 4)));
    assert_eq!(
        service.field_names(&tree, field).collect::<Vec<_>>(),
        [node(Node::Ident, 2), node(Node::Ident, 3)]
    );
    assert_eq!(
        service.field_bits(AstField::TypeParams),
        FieldCode::from(70_u16)
    );
    assert_eq!(
        service.field_name(AstField::TypeParams),
        NameText::from("type-params")
    );
    let expected = ryo_language::FieldNames(
        AstField::iter()
            .map(|role| NameText::from(<&'static str>::from(role)))
            .collect(),
    );
    assert_eq!(service.vocabulary(), expected);
    let mut target = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut builder = ryo_language::writer(
        &mut target,
        Count::from(crate::domain::syntax::service::kinds().count()),
    );
    let mut out = crate::domain::modfile::types::GoTreeWriter {
        builder: &mut builder,
    };
    out.enter(Kind::Node(Node::ValueSpec), Offset::from(0_u32));
    out.enter(Kind::Node(Node::Ident), Offset::from(0_u32));
    out.leave(Offset::from(1_u32));
    out.leave(Offset::from(1_u32));
    assert_eq!(
        service.classify(&mut builder, ByteSlice::from(b"x".as_slice()), tree.file),
        Count::from(2_usize)
    );
    assert_eq!(
        ryo_language::finished(&mut builder).field_of(Position::from(1_u32)),
        FieldCode::from(44_u16)
    );
}
