//! The `spec_facts` service's cases: the interpolations of the f-strings of a source, each with the f-string that holds it and
//! the interpolation whose format spec it stands in.
use super::interface::SpecFactsServicePort;
use super::types::{OwnedField, SpecOrdinal};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::{NodeIndexServicePort, NodeServicePort as _};
use crate::domain::node::service::NodeService;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::syntax_files;
use crate::fixtures::syntax_files::SyntaxFixture;
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::{
    Count, FieldCode, FileTrees, Instruments, MeasurementCount, OutcomeName, PointName, Position,
};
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
        let mut owned = Vec::new();
        let facts = super::factory::new(NodeService, QuietKit);
        facts.owned_fields(file, &mut owned);
        for group in owned.chunk_by(|left, right| left.owner == right.owner) {
            for each in group {
                let parent = facts
                    .parent_place(file, group, *each)
                    .map_or_else(|| "-".to_owned(), |place| place.0.to_string());
                shown.push(format!(
                    "{}:{}^{parent}",
                    <&str>::from(NodeService.written(file, each.owner)),
                    <&str>::from(NodeService.written(file, each.field))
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
    let table = FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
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
    let expected = vec![outer, inner];
    let mut fields = Vec::new();
    assert_ne!(fields, expected);
    service.owned_fields(&file, &mut fields);
    assert_eq!(fields, expected);
    assert_eq!(service.owner(&file, inner.field), Some(owner));
    assert_eq!(service.owner(&file, owner), None);
    assert_eq!(
        service.parent_place(&file, &expected, inner),
        Some(SpecOrdinal(0))
    );
    assert_eq!(service.parent_place(&file, &expected, outer), None);
}
#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::domain::node::factory::new(),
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
        NodeService.index_of(position)
    }
    fn field_code(&self, field: Field) -> FieldCode {
        self.requested.borrow_mut().push(field);
        NodeService.field_code(if field == Field::FormatSpec {
            self.spec
        } else {
            field
        })
    }
}

#[test]
fn worker_index_controls_nested_field_ownership() {
    syntax_files::with_file("f'{x:{width}}'\n", &mut |file| {
        let requests = RefCell::new(Vec::new());
        let kit = FieldKit::default();
        let ordinary = super::factory::new(NodeService, QuietKit);
        let linked = super::factory::new(
            FieldIndex {
                requested: &requests,
                spec: Field::FormatSpec,
            },
            kit.clone(),
        );
        let mut expected = Vec::new();
        let mut actual = Vec::new();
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
            <&str>::from(NodeService.written(file, outer.owner)),
            "f'{x:{width}}'"
        );
        assert_eq!(
            linked.parent_place(file, &actual, *inner),
            Some(SpecOrdinal(0))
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
            <&str>::from(NodeService.written(file, nested.field)),
            "{width}"
        );
    });
}
