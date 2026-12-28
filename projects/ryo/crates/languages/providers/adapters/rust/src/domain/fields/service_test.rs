//! Verify `FieldsServicePort` role assignment, field codes, and vocabulary ordering.
use super::interface::FieldsServicePort;
use super::types::SiblingContext;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::labels::factory as labels;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::labels::types::{Category, Closing, Field, Following, Precedence};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use std::borrow::Cow;
use strum::IntoEnumIterator as _;

/// Scenarios exercising `FieldsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Verifies `vocabulary()` contains the `name` field and `role` assigns it to a `Fn`'s `Name`.
    FunctionNameField,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = Cow<'static, str>;
/// Case refusal type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("assigns_name_field_to_function_name_node"),
    word: Word::Succeeds,
    input: || Scenario::FunctionNameField,
    expect: Expect::Value(Value::Borrowed("name,found")),
}];

/// Default neutral sibling context for kind-determined role lookups.
const NEUTRAL: SiblingContext = SiblingContext {
    prior: Precedence::Alone,
    trees: Precedence::Alone,
    closing: Closing::Last,
    separator: Following::Unseparated,
};

fn subject(Scenario::FunctionNameField: Input) -> Value {
    let fields = super::factory::new(QuietKit, labels::new(QuietKit));
    let code = fields.field_bits(Field::Name);
    let names = fields.vocabulary();
    assert_eq!(
        crate::factory::new(QuietKit).grammar().fields,
        names,
        "provider grammar fields must match field classifier vocabulary"
    );
    assert_eq!(
        names.0.len(),
        Field::iter().count(),
        "vocabulary must list every field variant once"
    );
    for field in Field::iter() {
        let index = usize::from(u16::from(fields.field_bits(field)));
        assert_eq!(
            names.0.get(index).copied().map(<&str>::from),
            Some(<&str>::from(field)),
            "field code index must match enum spelling"
        );
    }
    let label = names
        .0
        .get(usize::from(u16::from(code)))
        .expect("name code in vocabulary");
    let assigned = fields.role(Kind::Node(Node::Fn), Kind::Node(Node::Name), NEUTRAL);
    let status = if assigned == code { "found" } else { "missing" };
    Value::Owned(format!("{},{status}", <&str>::from(*label)))
}

/// A selected grammar can change the emitted field without changing the caller.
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

/// Shared behavioral check for any `FieldsServicePort`.
fn check(service: &impl FieldsServicePort) {
    assert_eq!(
        service.field_bits(Field::Name),
        FieldCode(1_u16),
        "Field::Name must map to code 1"
    );
    assert_eq!(
        service.role(Kind::Node(Node::Fn), Kind::Node(Node::Name), NEUTRAL),
        service.field_bits(Field::Name),
        "Fn Name child must receive Field::Name"
    );
}

#[test]
fn succeeds() {
    let default_fields = super::factory::new(QuietKit, labels::new(QuietKit));
    check(&default_fields);
    let selected = super::factory::new(QuietKit, Renamed(labels::new(QuietKit)));
    assert_eq!(
        selected.role(Kind::Node(Node::Fn), Kind::Node(Node::Name), NEUTRAL),
        selected.field_bits(Field::Rename),
        "custom labels must override kind-determined role"
    );
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
