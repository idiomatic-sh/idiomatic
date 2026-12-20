//! Verify both the returned classifier and how the tree owner applies it.
use super::interface::FieldsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::labels::factory as labels;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::labels::types::{Category, Field};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, Leaf, TokenBitWord};
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as _;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as _;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use std::borrow::Cow;
use strum::IntoEnumIterator as _;

/// Scenarios exercising `FieldsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Verifies `names()` contains the `name` field and `field_of` assigns it to a `Fn`'s `Name`.
    FunctionNameField,
}

/// Case table for `fields`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = Cow<'static, str>;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("assigns_name_field_to_function_name_node"),
    word: Word::Succeeds,
    input: || Scenario::FunctionNameField,
    expect: Expect::Value(Value::Borrowed("name,found")),
}];

/// Write the function and its name through the same field pass used by the walk.
fn classified_function(service: &impl FieldsServicePort<Instruments = QuietKit>) -> impl TreeRead {
    let mut table = ryo_provider_fixtures::trees(QuietKit).empty();
    let writer = TreeRead::writer(&mut table, Count(syntax_types::kinds().count()));
    writer.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Fn)),
        0.into(),
        0_u32.into(),
    );
    writer.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Name)),
        0.into(),
        3_u32.into(),
    );
    writer.leave_node(4_u32.into());
    writer.leave_node(9_u32.into());
    let mut fields = writer.take_fields();
    for (index, field) in (0_u32..=u32::MAX).zip(&mut fields.0) {
        *field = service.classify(&[])(writer.as_ref(), Position::from(index));
    }
    writer.publish_fields(fields);
    let _published = TreeRead::finished(writer).as_ref();
    table
}

fn subject(Scenario::FunctionNameField: Input) -> Value {
    let fields = super::factory::new(QuietKit, labels::new(QuietKit));
    let code = fields.field_bits(Field::Name);
    let names = fields.vocabulary();
    assert_eq!(
        crate::fixtures::contracts::walk().vocabulary().fields,
        names
    );
    assert_eq!(names.0.len(), Field::iter().count());
    for field in Field::iter() {
        let index = usize::from(u16::from(fields.field_bits(field)));
        assert_eq!(
            names.0.get(index).copied().map(<&str>::from),
            Some(<&str>::from(field))
        );
    }
    let label = names
        .0
        .get(usize::from(u16::from(code)))
        .expect("name code in vocabulary");
    let status = if classified_function(&fields).field_of(Position::from(1_u32)) == code {
        "found"
    } else {
        "missing"
    };
    Value::Owned(format!("{},{status}", <&str>::from(*label)))
}

fn check(service: &impl FieldsServicePort<Instruments = QuietKit>) {
    let expected = FieldNames(
        include_str!("../../../tests/fixtures/field_names/expected.txt")
            .lines()
            .map(NameText::from)
            .collect(),
    );
    assert_eq!(service.vocabulary(), expected);
    assert_eq!(
        service.field_bits(Field::Name),
        ryo_language::FieldCode(1_u16)
    );
    assert_eq!(
        service.leaf_at(&[TokenBitWord(1)], Position::from(0_u32)),
        Leaf::Token
    );
    assert_eq!(service.leaf_at(&[], Position::from(1_u32)), Leaf::Node);
    let table = classified_function(service);
    let name = service.field_bits(Field::Name);
    assert_eq!(&table.as_ref()[name], &[Position::from(1_u32)]);
    assert_eq!(
        service.classify(&[])(table.as_ref(), Position::from(1_u32)),
        ryo_language::FieldCode(1_u16)
    );
    assert_eq!(
        table.field_of(Position::from(1_u32)),
        ryo_language::FieldCode(1_u16)
    );
}

/// A selected grammar can change the emitted field without changing the walk.
#[derive(Clone)]
struct Renamed<L>(L);

impl<L: LabelsServicePort> LabelsServicePort for Renamed<L> {
    type Instruments = L::Instruments;
    fn field_name(&self, field: Field) -> NameText<'static> {
        self.0.field_name(field)
    }
    fn category(&self, element: Kind) -> Category {
        self.0.category(element)
    }
    fn token_role(&self, parent_kind: Kind, element: Kind) -> Field {
        self.0.token_role(parent_kind, element)
    }
    fn kind_role(&self, element: Kind) -> Field {
        if element == Kind::Node(Node::Name) {
            Field::Rename
        } else {
            self.0.kind_role(element)
        }
    }
    fn names(&self) -> FieldNames {
        self.0.names()
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit, labels::new(QuietKit)));
    let selected = super::factory::new(QuietKit, Renamed(labels::new(QuietKit)));
    assert_eq!(
        classified_function(&selected).field_of(Position::from(1_u32)),
        selected.field_bits(Field::Rename)
    );
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
