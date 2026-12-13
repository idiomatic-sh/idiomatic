//! Unit tests for `domain::syntax`: kind bit round-tripping and unique kind names.

use super::interface::Syntax as _;
use super::service::{SyntaxService, kind_bits, kind_name, kind_of, kinds};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Category;
use crate::domain::syntax::types::Kind;
use std::collections::BTreeSet;

/// Test question for the `syntax` domain service.
type Input = fn() -> String;
/// Empty diagnostic string on pass.
type Value = String;
/// Infallible test subject.
type Failure = ();

/// Case rows verifying every syntax kind round-trips its bits and has a unique non-empty name.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_syntax_kind_round_trips_bits_and_has_unique_name"),
        word: Word::Succeeds,
        input: || kinds_roundtrip,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("selected_syntax_classifies_both_expression_projections"),
        word: Word::Succeeds,
        input: || projections,
        expect: Expect::Value(String::new()),
    },
];

/// Run a syntax classification or vocabulary case.
fn subject(input: Input) -> Value {
    input()
}

/// Checks every syntax kind's bit round-trip and name uniqueness.
fn kinds_roundtrip() -> Value {
    let syntax = SyntaxService::new(crate::fixtures::contract::QuietKit);
    let vocabulary = syntax.names();
    let mut seen_names = BTreeSet::new();
    let mut seen_bits = BTreeSet::new();
    for kind in kinds() {
        let bits = kind_bits(kind);
        if kind_of(bits) != kind {
            return format!("kind {kind:?} did not round-trip bits {bits:?}");
        }
        if vocabulary.0.get(usize::from(u16::from(bits))) != Some(&kind_name(kind)) {
            return format!("registered syntax vocabulary disagrees with {kind:?} at {bits:?}");
        }
        let name = <&str>::from(kind_name(kind));
        if name.is_empty() {
            return format!("kind {kind:?} had empty name");
        }
        if !seen_names.insert(name) {
            return format!("duplicate kind name `{name}`");
        }
        if !seen_bits.insert(u16::from(bits)) {
            return format!("duplicate kind bits for {kind:?}");
        }
        if matches!(kind, Kind::Token(_) | Kind::Extra(_))
            && syntax.category_of(bits) != Category::Other
        {
            return format!("non-node kind {kind:?} had non-Other category");
        }
    }
    if seen_names.is_empty() {
        return "syntax must declare at least one kind".to_owned();
    }
    String::new()
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Treat the module root as an expression for both row writers.
#[derive(Clone, Copy)]
struct ModuleExpression;

impl super::interface::Syntax for ModuleExpression {
    fn names(&self) -> ryo_language::WalkKinds {
        super::service::kind_names(&crate::fixtures::contract::QuietKit)
    }
    fn category_of(&self, bits: ryo_language::KindBits) -> Category {
        assert_eq!(
            bits,
            kind_bits(Kind::Node(crate::domain::nodes::types::Node::Module))
        );
        Category::Expression
    }
}

/// Retain exactly the ids emitted by the type projection.
struct Ids(Vec<ryo_language::NodeId>);
impl ryo_language::Rows<ryo_language::ExpressionTypeRow> for Ids {
    fn write(&mut self, row: ryo_language::ExpressionTypeRow) {
        self.0.push(row.id);
    }
    fn partial(&mut self, _cause: ryo_language::ReportText<'_>, _missing: ryo_language::Missing) {
        panic!("complete source")
    }
    fn partial_at(
        &mut self,
        _file: ryo_language::FileId,
        _cause: ryo_language::ReportText<'_>,
        _missing: ryo_language::Missing,
    ) {
        panic!("complete file")
    }
}

/// A normal module root has no expression rows. Reclassification must affect both projections.
fn projections() -> String {
    use crate::domain::expression_shapes::{
        interface::ExpressionShapes as _, service::ExpressionShapesService,
    };
    use crate::domain::expression_types::{
        interface::ExpressionTypes as _,
        service::ExpressionTypesService,
        types::{BasicType, Resolution},
    };
    use crate::domain::model_names::types::FixedWords;
    use crate::domain::node_projection::interface::NodeRows as _;
    use crate::fixtures::contract::QuietKit;
    let nodes = crate::python_nodes(&QuietKit);
    let shapes = ExpressionShapesService::new(nodes, ModuleExpression, QuietKit);
    let types = ExpressionTypesService::new(
        nodes,
        ModuleExpression,
        crate::model_names(&QuietKit),
        QuietKit,
    );
    let mut words = crate::fixtures::walking::walk_words(&crate::fixtures::contracts::walk())
        .expect("fixed vocabulary");
    crate::fixtures::syntax_files::with_file("1\n", &mut |file| {
        let root = ryo_language::Position::from(0_u32);
        let node = nodes.node_cell(file, root);
        assert!(
            crate::shape_rows(QuietKit)
                .shape_row(file, root, root)
                .is_none()
        );
        assert_eq!(
            shapes.shape_row(file, root, root).map(|row| row.id),
            Some(node)
        );
        let mut ids = Ids(Vec::new());
        let mut memo = FixedWords::default();
        let resolution = Resolution::Atom(BasicType::Integer);
        crate::type_rows(QuietKit).type_rows(
            file,
            &mut words,
            &mut memo,
            root,
            &resolution,
            &mut ids,
        );
        assert_eq!(ids.0, []);
        types.type_rows(file, &mut words, &mut memo, root, &resolution, &mut ids);
        assert_eq!(ids.0, [node]);
    });
    String::new()
}
