//! Query vocabulary and source-order schema contracts.
use super::errors::OperatorFault;
use super::interface::OperatorCatalogServicePort;
use super::types::{OperatorWord, ProjectArguments};
use crate::operator_catalog::concepts::operator_bindings;
use crate::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use crate::operator_catalog::concepts::operator_selection::interface::OperatorSelectionServicePort;
use crate::{
    operands::types::StepInputs, operator_catalog::errors::InvalidPatternFault,
    operator_catalog::errors::NoColumnNamedFault, operator_catalog::errors::UnsupportedRenderFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorLookup,
    operator_catalog::types::OperatorName, operator_catalog::types::SetArguments,
    operator_catalog::types::WorklistArguments,
};
use CellKind::{File, Node, Number};
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};

fn column(spelling: &str) -> ColumnName {
    spelling.to_owned().into()
}
fn schema(names: &[(&str, CellKind)]) -> Shape {
    names
        .iter()
        .map(|(name, kind)| ShapeColumn {
            name: column(name),
            kind: *kind,
        })
        .collect::<Vec<_>>()
        .into()
}

#[test]
fn typed_call_tags_match_the_selected_items_for_every_physical_operator() {
    let catalog = super::factory::new(operator_bindings::factory::new(Off), Off);
    let mut observed = Vec::new();
    for call in crate::test_operations::calls() {
        let name = OperatorName::from(&call);
        assert_eq!(catalog.name(&call), name);
        observed.push(name);
    }
    for &name in catalog.operators() {
        // Join is an authored alias of Select with no independent physical call.
        if name != OperatorName::Join {
            assert!(
                observed.contains(&name),
                "missing physical call for {name:?}"
            );
        }
    }
}

#[test]
fn catalog_contract() {
    check(&super::factory::new(
        operator_bindings::factory::new(Off),
        Off,
    ));
}

fn check(
    catalog: &(
         impl OperatorCatalogServicePort
         + OperatorSelectionServicePort<Items: OperatorBindingsServicePort>
     ),
) {
    let authored = [
        OperatorName::SpanBetween,
        OperatorName::SpanBounds,
        OperatorName::SourceMatches,
        OperatorName::RenderSyntax,
        OperatorName::FitsRendered,
        OperatorName::Replace,
        OperatorName::OrderedMatch,
        OperatorName::AsOf,
        OperatorName::OrderedDfs,
        OperatorName::Worklist,
        OperatorName::Select,
        OperatorName::Project,
        OperatorName::Extend,
        OperatorName::Join,
        OperatorName::Union,
        OperatorName::Intersection,
        OperatorName::Difference,
        OperatorName::Antijoin,
        OperatorName::GroupCount,
        OperatorName::GroupDigest,
        OperatorName::GroupMin,
        OperatorName::GroupMax,
        OperatorName::GroupOrdinal,
        OperatorName::Capture,
        OperatorName::Words,
        OperatorName::Rank,
        OperatorName::Axis,
        OperatorName::Rows,
        OperatorName::Closure,
        OperatorName::Follow,
        OperatorName::Cycles,
        OperatorName::Order,
        OperatorName::Prefixes,
        OperatorName::SubtreeClass,
    ];
    assert_eq!(catalog.operators(), authored);
    assert_eq!(
        catalog.find("project".into()),
        OperatorLookup::Named(OperatorName::Project)
    );
    assert_eq!(catalog.find("base".into()), OperatorLookup::Unknown);
    assert_eq!(
        catalog.word(OperatorName::Project),
        OperatorWord::from("project")
    );

    let project = OperatorCall::Project(ProjectArguments {
        from: 7.into(),
        columns: vec![column("line"), column("file")],
    });
    let input = schema(&[("file", File), ("id", Node), ("line", Number)]);
    let expected = schema(&[("line", Number), ("file", File)]);
    assert_eq!(
        catalog.selected_operators().sources(&project),
        StepInputs(vec![7.into()])
    );
    assert_eq!(catalog.name(&project), OperatorName::Project);
    assert_eq!(catalog.inputs(&project), StepInputs(vec![7.into()]));
    assert_eq!(catalog.shape(&project, &[&input]), Ok(expected));
    assert_eq!(
        catalog.shape(&project, &[]),
        Err(OperatorFault::MissingInput)
    );
}

#[test]
fn every_name_round_trips() {
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let names = catalog.operators();
    assert_eq!(names.len(), 34);
    assert_eq!(names.first(), Some(&OperatorName::SpanBetween));
    assert_eq!(names.last(), Some(&OperatorName::SubtreeClass));
    for name in names {
        assert!(
            matches!(catalog.find(catalog.word(*name)),OperatorLookup::Named(found) if found==*name)
        );
    }
    assert!(matches!(
        catalog.find("join".into()),
        OperatorLookup::Named(OperatorName::Join)
    ));
    assert!(matches!(
        catalog.find("base".into()),
        OperatorLookup::Unknown
    ));
}
#[test]
fn inputs_in_written_order() {
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let left = 1.into();
    let right = 2.into();
    let call = OperatorCall::Difference(SetArguments {
        left,
        right,
        written_inputs: StepInputs(vec![right, left]),
    });
    let lhs = schema(&[("lhs", CellKind::Span)]);
    let rhs = schema(&[("rhs", CellKind::Symbol)]);
    assert_eq!(catalog.inputs(&call), StepInputs(vec![right, left]));
    assert_eq!(catalog.shape(&call, &[&rhs, &lhs]), Ok(lhs.clone()));
    let duplicate = OperatorCall::Intersection(SetArguments {
        left,
        right: left,
        written_inputs: StepInputs(vec![left, left]),
    });
    assert_eq!(catalog.inputs(&duplicate), StepInputs(vec![left, left]));
}

#[test]
fn shape_from_inputs_only() {
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let roots = schema(&[("root", Node), ("file", File), ("state", Number)]);
    let edges = schema(&[
        ("source", Node),
        ("destination", Node),
        ("file", File),
        ("position", Number),
        ("before", Number),
        ("after", Number),
    ]);
    let lattice = schema(&[("lower", Number), ("upper", Number)]);
    let from = 0.into();
    let edge_step = 1.into();
    let lattice_step = 2.into();
    let call = OperatorCall::Worklist(WorklistArguments {
        from,
        edges: edge_step,
        lattice: lattice_step,
        root: column("root"),
        state: column("state"),
        source: column("source"),
        destination: column("destination"),
        order: column("position"),
        before: column("before"),
        after: column("after"),
        lower: column("lower"),
        upper: column("upper"),
        output: column("reached"),
        root_keys: vec![column("file")],
        edge_keys: vec![column("file")],
        written_inputs: StepInputs(vec![lattice_step, from, edge_step]),
    });
    let actual = catalog
        .shape(&call, &[&lattice, &roots, &edges])
        .expect("build 139 worklist schema");
    let expected = schema(&[
        ("file", File),
        ("root", Node),
        ("source", Node),
        ("destination", Node),
        ("position", Number),
        ("before", Number),
        ("reached", Number),
    ]);
    assert_eq!(actual.as_ref(), expected.as_ref());
    assert!(matches!(
        catalog.shape(&call, &[&lattice, &roots]),
        Err(OperatorFault::MissingInput)
    ));
}

/// Keep the public text printed before moving the messages onto the error vocabulary.
#[test]
fn fault_messages_preserve_external_diagnostics() {
    let cases = [
        (OperatorFault::SourceNotText, "a source that is no text"),
        (OperatorFault::LiteralRowWidth, "literal row width"),
        (
            OperatorFault::DuplicateDfsOrder,
            "duplicate ordered-dfs order",
        ),
        (OperatorFault::DuplicateOrder, "duplicate order"),
        (OperatorFault::Interrupted, "interrupted"),
        (
            OperatorFault::InvalidSourceMatchSpan,
            "invalid source-match span",
        ),
        (OperatorFault::InvalidSpan, "invalid span"),
        (OperatorFault::InvalidSpanBounds, "invalid span bounds"),
        (OperatorFault::MissingInput, "missing input"),
        (OperatorFault::NotALattice, "not a lattice"),
        (OperatorFault::NotRun, "not run"),
        (OperatorFault::ShapeMismatch, "shape mismatch"),
        (OperatorFault::Unbound, "unbound"),
        (OperatorFault::UnboundCaptureFile, "unbound capture file"),
        (OperatorFault::UnboundCaptureText, "unbound capture text"),
        (OperatorFault::UnboundKey, "unbound key"),
        (OperatorFault::WrongBinding, "wrong binding"),
        (OperatorFault::WrongOperation, "wrong operation"),
        (OperatorFault::WrongTest, "wrong test"),
        (
            OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: "missing".to_owned().into(),
                shape: schema(&[("second", File), ("first", Number)]),
            })),
            "no column missing in [\"second\", \"first\"]",
        ),
        (
            OperatorFault::InvalidPattern(Box::new(InvalidPatternFault {
                pattern: "[".to_owned().into(),
                reason: "unclosed class".to_owned().into(),
            })),
            "regex [: unclosed class",
        ),
        (
            OperatorFault::MissingCapture(Box::new("word".to_owned().into())),
            "missing capture word",
        ),
        (
            OperatorFault::NoSuchColumn { index: 98.into() },
            "no column 98",
        ),
        (
            OperatorFault::UnsupportedRender(Box::new(UnsupportedRenderFault {
                context: "annotation".to_owned().into(),
                reason: 7.into(),
            })),
            "unresolved render in annotation: 7",
        ),
        (
            OperatorFault::RenderRefused {
                refusal: "no renderer for statement".to_owned().into(),
            },
            "no renderer for statement",
        ),
        (
            OperatorFault::Fill("provider detail".to_owned().into()),
            "provider detail",
        ),
        (OperatorFault::Withheld(7.into()), "withheld input 7"),
    ];
    for (fault, expected) in cases {
        assert_eq!(fault.to_string(), expected);
        assert!(std::error::Error::source(&fault).is_none());
    }
}

mod schema;
mod selection;
