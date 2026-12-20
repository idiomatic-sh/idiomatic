//! The `node_fields` service's cases: the fields the children of a node fill, as its typed node says them, in the order they are
//! written.
use super::interface::NodeFieldsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::domain::node::types::{ChildField, ChildFields, Placed};
use crate::fixtures::contract::QuietKit;
use ruff_python_ast::{AnyNodeRef, ModModule};

/// Select the whole module or its first statement for field projection.
#[derive(Clone, Copy)]
enum Subject {
    /// Project the module body.
    Module,
    /// Project the first top-level statement.
    Statement,
}

/// Source and syntax node to project.
type Input = (&'static str, Subject);
/// The names of the fields, in order, joined by a space.
type Value = &'static str;
/// A source the parser refuses, or with no statement.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_module_places_both_statements_in_its_body"),
        word: Word::Succeeds,
        input: || ("import os\nprint(os.sep)\n", Subject::Module),
        expect: Expect::Value("body body"),
    },
    Case {
        name: CaseName("a_function_s_children_fill_its_fields_in_written_order"),
        word: Word::Succeeds,
        input: || {
            (
                "@decorated\ndef function(parameter) -> int:\n    pass\n",
                Subject::Statement,
            )
        },
        expect: Expect::Value("decorator-list name args returns body"),
    },
    Case {
        name: CaseName("a_loop_s_else_fills_orelse"),
        word: Word::Succeeds,
        input: || {
            (
                "for item in items:\n    pass\nelse:\n    pass\n",
                Subject::Statement,
            )
        },
        expect: Expect::Value("target iter body orelse"),
    },
];

fn subject((source, target): Input) -> Result<Value, Failure> {
    let parsed = ruff_python_parser::parse_module(source).map_err(|_refused| ())?;
    let node = match target {
        Subject::Module => AnyNodeRef::ModModule(parsed.syntax()),
        Subject::Statement => AnyNodeRef::from(parsed.syntax().body.first().ok_or(())?),
    };
    let mut fields = ChildFields::default();
    super::factory::new(
        QuietKit,
        crate::domain::expression_fields::factory::new(QuietKit),
    )
    .child_fields(
        Placed {
            node,
            field: Field::Body,
            parent: None,
        },
        &mut fields,
    );
    let names: Vec<&'static str> = fields.iter().map(|each| each.field.into()).collect();
    Ok(Box::leak(names.join(" ").into_boxed_str()))
}

/// The fixture contains a single statement in the module body.
fn statement(module: &ModModule) -> Vec<ChildField<'_>> {
    let [first] = module.body.as_slice() else {
        panic!("expected exactly one statement")
    };
    vec![ChildField {
        field: Field::Body,
        child: AnyNodeRef::from(first),
    }]
}

/// Both direct and tree traversal paths retain the module's actual child.
fn check(service: &impl NodeFieldsServicePort) {
    let parsed = ruff_python_parser::parse_module("pass").expect("one statement");
    let module = parsed.syntax();
    let expected = statement(module);
    let mut body = ChildFields::default();
    assert_ne!(body.0, expected);
    service.module_body(module, &mut body);
    assert_eq!(body.0, expected);
    let placed = Placed {
        node: AnyNodeRef::ModModule(module),
        field: Field::Body,
        parent: None,
    };
    let mut fields = ChildFields::default();
    assert_ne!(fields.0, expected);
    service.child_fields(placed, &mut fields);
    assert_eq!(fields.0, expected);
}

#[test]
fn succeeds() {
    let expressions = crate::domain::expression_fields::factory::new(QuietKit);
    check(&super::factory::new(QuietKit, expressions));
    cases::run(CASES, Word::Succeeds, subject);
}
