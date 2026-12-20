//! The `spec_facts` service's cases: the interpolations of the f-strings of a source, each with the f-string that holds it and
//! the interpolation whose format spec it stands in.
use super::interface::SpecFactsServicePort;
use super::types::{OwnedField, OwnedFields, ParentSpecPlace, SpecOrdinal, SpecOwner};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::{NodeIndexServicePort, NodeServicePort as _};
use crate::fixtures as syntax_files;
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::QuietKit;
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::TreesServicePort as FileTrees;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A source.
type Input = &'static str;
/// Each interpolation as `<f-string>:<interpolation>^<place of its parent>`, joined by `|`.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName(
            "an_interpolation_in_a_format_spec_belongs_to_the_f_string_and_has_a_parent",
        ),
        word: Word::Succeeds,
        input: || "f'{a:{b}}{c}'\n",
        expect: Expect::Value("f'{a:{b}}{c}':{a:{b}}^-|f'{a:{b}}{c}':{b}^0|f'{a:{b}}{c}':{c}^-"),
    },
    Case {
        name: CaseName("an_f_string_inside_an_interpolation_holds_its_own"),
        word: Word::Succeeds,
        input: || "f'{f\"{a}\"}'\n",
        expect: Expect::Value("f'{f\"{a}\"}':{f\"{a}\"}^-|f\"{a}\":{a}^-"),
    },
];

fn subject(source: Input) -> &'static str {
    let mut shown: Vec<String> = Vec::new();
    syntax_files::with_file(source, &mut |file| {
        let mut owned = OwnedFields::default();
        let facts = super::factory::new(crate::fixtures::contracts::nodes(), QuietKit);
        facts.owned_fields(file, &mut owned);
        for group in owned.chunk_by(|left, right| left.owner == right.owner) {
            for each in group {
                let parent = Option::<SpecOrdinal>::from(facts.parent_place(file, group, *each))
                    .map_or_else(|| "-".to_owned(), |place| place.0.to_string());
                shown.push(format!(
                    "{}:{}^{parent}",
                    <&str>::from(crate::fixtures::contracts::nodes().written(file, each.owner)),
                    <&str>::from(crate::fixtures::contracts::nodes().written(file, each.field))
                ));
            }
        }
    });
    Box::leak(shown.join("|").into_boxed_str())
}

/// Read the two nested fields and verify their ownership and parent order.
fn check(service: &impl SpecFactsServicePort) {
    let source = "f'{x:{width}}'\n";
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let walked = SyntaxFixture::new(source, parsed.syntax(), table);
    let file = walked.file();
    let owner = Position::from(2_u32);
    let outer = OwnedField {
        owner,
        field: Position::from(4_u32),
    };
    let inner = OwnedField {
        owner,
        field: Position::from(7_u32),
    };
    let expected = OwnedFields(vec![outer, inner]);
    let mut fields = OwnedFields::default();
    assert_ne!(fields, expected);
    service.owned_fields(&file, &mut fields);
    assert_eq!(fields, expected);
    assert_eq!(service.owner(&file, inner.field), SpecOwner::Owned(owner));
    assert_eq!(service.owner(&file, owner), SpecOwner::Outside);
    assert_eq!(
        service.parent_place(&file, &expected, inner),
        ParentSpecPlace::Nested(SpecOrdinal(0))
    );
    assert_eq!(
        service.parent_place(&file, &expected, outer),
        ParentSpecPlace::TopLevel
    );
}
#[test]
fn succeeds() {
    worker_index_controls_nested_field_ownership();
    check(&super::factory::new(
        crate::fixtures::contracts::nodes(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Record the worker's interpolation pass.
#[derive(Clone, Debug, Default)]
struct FieldKit(Arc<AtomicUsize>);

impl Instruments for FieldKit {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        assert_eq!(
            point,
            PointName::from(
                "ryo_python::domain::spec_facts::service::SpecFactsService.owned_fields"
            )
        );
        assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 0);
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(
            start,
            PointName::from(
                "ryo_python::domain::spec_facts::service::SpecFactsService.owned_fields"
            )
        );
        assert_eq!(counts.len(), 0);
        assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 1);
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Override just the format-spec field while recording the traversal.
struct FieldIndex<'a> {
    requested: &'a RefCell<Vec<Field>>,
    spec: Field,
}
impl NodeIndexServicePort for FieldIndex<'_> {
    fn index_of(&self, position: Position) -> Count {
        crate::fixtures::contracts::nodes().index_of(position)
    }
    fn field_code(&self, field: Field) -> FieldCode {
        self.requested.borrow_mut().push(field);
        crate::fixtures::contracts::nodes().field_code(if field == Field::FormatSpec {
            self.spec
        } else {
            field
        })
    }
}

fn worker_index_controls_nested_field_ownership() {
    syntax_files::with_file("f'{x:{width}}'\n", &mut |file| {
        let requests = RefCell::new(Vec::new());
        let kit = FieldKit::default();
        let ordinary = super::factory::new(crate::fixtures::contracts::nodes(), QuietKit);
        let linked = super::factory::new(
            FieldIndex {
                requested: &requests,
                spec: Field::FormatSpec,
            },
            kit.clone(),
        );
        let mut expected = OwnedFields::default();
        let mut actual = OwnedFields::default();
        ordinary.owned_fields(file, &mut expected);
        linked.owned_fields(file, &mut actual);
        assert_eq!(actual, expected);
        assert_eq!(kit.0.load(Ordering::SeqCst), 2);
        assert_eq!(*requests.borrow(), [Field::FormatSpec; 3]);
        let [outer, inner] = actual.as_slice() else {
            panic!("expected two interpolations")
        };
        assert_eq!(outer.owner, inner.owner);
        assert_eq!(
            <&str>::from(crate::fixtures::contracts::nodes().written(file, outer.owner)),
            "f'{x:{width}}'"
        );
        assert_eq!(
            linked.parent_place(file, &actual, *inner),
            ParentSpecPlace::Nested(SpecOrdinal(0))
        );
        requests.borrow_mut().clear();
        let redirected = super::factory::new(
            FieldIndex {
                requested: &requests,
                spec: Field::Annotation,
            },
            QuietKit,
        );
        redirected.owned_fields(file, &mut actual);
        let [carrier, nested] = actual.as_slice() else {
            panic!("expected two interpolations")
        };
        assert_ne!(carrier.owner, nested.owner);
        assert_eq!(*requests.borrow(), [Field::FormatSpec; 2]);
        assert_eq!(
            <&str>::from(crate::fixtures::contracts::nodes().written(file, nested.field)),
            "{width}"
        );
    });
}
