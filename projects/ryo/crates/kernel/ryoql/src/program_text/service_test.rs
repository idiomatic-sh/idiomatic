//! Whole-document refusals and fragment source ranges.
use super::interface::ProgramGrammar as _;
use crate::query_tokens::types::StepIdentity;
use crate::{Syntax as _, SyntaxError, cases::parser};
use winnow::Parser as _;
const FRAGMENT_DOCUMENT: &str = "import nested from \"shared/predicate\";\ninput candidates: relation<id: node, file: file, span: span, line: number>;\nparam inline-pattern: string;\nparam range-pattern: string;\noutput relation<id: node, file: file, span: span>;\nlet violations = select id, file, span from candidates;\nreturn violations;";
const MISSPELLED: &str = "let a = selekt * from \"x\"; emit a subject path key(path);";
const TWO_EMITS: &str =
    "let a = select * from \"x\"; emit a subject path key(path); emit a subject path key(path);";
const UNCLOSED: &str = "let a = select * from \"syntax-tree\" where (kind = \"a\" or kind = \"b\";\nemit a subject \"file\" key(\"span\");";
const DANGLING_OR: &str = "let a = select * from \"syntax-tree\" where kind = \"a\" or;\nemit a subject \"file\" key(\"span\");";
#[test]
fn fragment_emit_is_rejected_at_its_original_module_span() {
    let fragment=crate::ryo_ql_syntax::service::query_module_source_try_new("fragment".into(),"output relation<id: node>;\nlet rows = select id from \"syntax-tree\";\nreturn rows;\nemit rows subject id key(id);".into()).unwrap();
    let modules = crate::ryo_ql_syntax::service::query_module_catalog_try_new([fragment]).unwrap();
    let bundle = crate::ryo_ql_syntax::service::with_modules(
        "root".into(),
        "let rows = select id from \"syntax-tree\"; emit rows subject id key(id);".into(),
        &modules,
    )
    .unwrap();
    let error = parser()
        .read_bundle(&bundle)
        .expect_err("fragment modules have return, not emit");
    assert!(
        matches!(error, SyntaxError::Located { origin, .. } if <&str>::from(crate::ryo_ql_syntax::service::query_source_id_text(&origin.source_id)) == "fragment" && usize::from(origin.span.start) > 0)
    );
}
#[test]
fn a_misspelled_keyword_is_unreadable() {
    assert!(matches!(
        parser().read(MISSPELLED.into()),
        Err(SyntaxError::Unreadable { .. })
    ));
}
#[test]
fn a_second_emit_line_is_unreadable() {
    assert!(matches!(
        parser().read(TWO_EMITS.into()),
        Err(SyntaxError::Unreadable { .. })
    ));
}
#[test]
fn an_unclosed_parenthesis_is_unreadable() {
    assert!(matches!(
        parser().read(UNCLOSED.into()),
        Err(SyntaxError::Unreadable { .. })
    ));
}
#[test]
fn an_or_with_nothing_after_it_is_unreadable() {
    assert!(matches!(
        parser().read(DANGLING_OR.into()),
        Err(SyntaxError::Unreadable { .. })
    ));
}
#[test]
fn fragment_document_reads_typed_signature_nested_import_and_return() {
    use winnow::stream::LocatingSlice;

    let parsed = (|cursor: &mut LocatingSlice<&str>| {
        crate::cases::grammar(instrumentation::Off).fragment_program(cursor)
    })
    .parse(LocatingSlice::new(FRAGMENT_DOCUMENT))
    .expect("fragment has a signature and result");
    assert_eq!(parsed.imports.len(), 1);
    assert_eq!(
        crate::program::service::spelling(&parsed.imports[0].alias),
        "nested"
    );
    assert_eq!(
        crate::program::service::spelling(&parsed.imports[0].module),
        "shared/predicate"
    );
    assert_eq!(parsed.inputs.len(), 1);
    assert_eq!(parsed.inputs[0].relation.columns.len(), 4);
    assert_eq!(parsed.parameters.len(), 2);
    assert_eq!(parsed.output.columns.len(), 3);
    assert_eq!(
        crate::program::service::spelling(&parsed.result.step.0),
        "violations"
    );

    let root = parser()
        .read(include_str!("../../tests/fixtures/check/django/rule.ryoql").into())
        .expect("the captured LOG009 import parses alongside its query statements");
    let expected_module = include_str!("../../tests/fixtures/check/django/fragments.list")
        .lines()
        .filter_map(|row| row.split_once('\t'))
        .find(|(_, path)| *path == "fragments/suppress-matches.ryoql")
        .expect("the independently captured module is present")
        .0;
    assert_eq!(root.imports.len(), 1);
    assert_eq!(
        crate::program::service::spelling(&root.imports[0].alias),
        "observation_matches"
    );
    assert_eq!(
        crate::program::service::spelling(&root.imports[0].module),
        expected_module
    );
}

#[test]
fn syntax_path_single_step_desugars_into_syntax_child_and_syntax_tree_steps() {
    use crate::{
        Columns, Condition, Expression, Joining, Renaming, SourceReference, WrittenOperand,
        WrittenTest,
    };

    let source = "let roots = select id from \"syntax-tree\" where kind = \"mod\";\nlet out = syntax_path(from=roots, kinds=[\"fn\"]);\nemit out subject file key(span);";
    let parsed = parser()
        .read(source.into())
        .expect("single-step syntax_path desugars cleanly");
    let step_names: Vec<&str> = parsed
        .steps
        .iter()
        .map(|step| crate::program::service::spelling(&step.name.0))
        .collect();
    assert_eq!(
        step_names,
        [
            "roots",
            "__syntax_path_out_0_edge",
            "__syntax_path_out_0_kind",
            "out",
        ]
    );

    let Expression::Select(edge) = &parsed.steps[1].expression else {
        panic!("edge step must be a select");
    };
    assert!(matches!(
        &edge.join,
        Joining::Joined(join)
            if matches!(&join.source.reference, SourceReference::Relation(rel) if crate::program::service::spelling(rel) == "syntax-child")
    ));

    let Expression::Select(kind_step) = &parsed.steps[2].expression else {
        panic!("kind step must be a select");
    };
    assert!(matches!(
        &kind_step.from.reference,
        SourceReference::Relation(rel) if crate::program::service::spelling(rel) == "syntax-tree"
    ));
    assert!(matches!(
        kind_step.filters.as_slice(),
        [Condition::Test(filter)]
            if filter.test == WrittenTest::Equal
                && matches!(&filter.left, WrittenOperand::Column(col) if col.column.as_ref() == "kind")
                && matches!(&filter.right, WrittenOperand::Text(lit) if crate::program::service::spelling(lit) == "fn")
    ));

    let Expression::Select(final_step) = &parsed.steps[3].expression else {
        panic!("final step must be a select");
    };
    let Columns::Listed(cols) = &final_step.columns else {
        panic!("final step must project explicit columns");
    };
    let projected: Vec<&str> = cols
        .iter()
        .map(|col| match &col.rename {
            Renaming::Renamed(name) => name.as_ref(),
            Renaming::Unchanged => panic!("expected renamed projection"),
        })
        .collect();
    assert_eq!(projected, ["from", "id", "file", "span", "text"]);
}

#[test]
fn syntax_path_multi_step_and_custom_id_desugar_deterministically_without_name_collisions() {
    let source = concat!(
        "let traits = select id as root_id from \"syntax-tree\" where kind = \"trait\";\n",
        "let __syntax_path_bounds_0_edge = select id from \"syntax-tree\";\n",
        "let bounds = syntax_path(from=traits, id=\"root_id\", kinds=[\"assoc-item-list\", \"type-alias\", \"type-bound-list\", \"type-bound\"]);\n",
        "emit bounds subject file key(span);",
    );
    let first = parser()
        .read(source.into())
        .expect("multi-step syntax_path desugars cleanly");
    let second = parser()
        .read(source.into())
        .expect("desugaring is deterministic across parses");
    assert_eq!(first, second);

    let step_names: Vec<&str> = first
        .steps
        .iter()
        .map(|step| crate::program::service::spelling(&step.name.0))
        .collect();
    assert_eq!(
        step_names,
        [
            "traits",
            "__syntax_path_bounds_0_edge",
            "__syntax_path_bounds_0_edge_1",
            "__syntax_path_bounds_0_kind",
            "__syntax_path_bounds_0_node",
            "__syntax_path_bounds_1_edge",
            "__syntax_path_bounds_1_kind",
            "__syntax_path_bounds_1_node",
            "__syntax_path_bounds_2_edge",
            "__syntax_path_bounds_2_kind",
            "__syntax_path_bounds_2_node",
            "__syntax_path_bounds_3_edge",
            "__syntax_path_bounds_3_kind",
            "bounds",
        ]
    );
}

#[test]
fn syntax_path_refuses_empty_kinds_and_invalid_arguments() {
    let invalid_cases = [
        (
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, kinds=[]); emit o subject file key(span);",
            "must not be empty",
        ),
        (
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, kinds=\"fn\"); emit o subject file key(span);",
            "must be a list",
        ),
        (
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, kinds=[1]); emit o subject file key(span);",
            "must be string literals",
        ),
        (
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, kinds=[\"\"]); emit o subject file key(span);",
            "must not be empty",
        ),
        (
            "let o = syntax_path(kinds=[\"fn\"]); emit o subject file key(span);",
            "requires a `from` argument",
        ),
        (
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r); emit o subject file key(span);",
            "requires a `kinds` argument",
        ),
        (
            "let o = syntax_path(from=123, kinds=[\"fn\"]); emit o subject file key(span);",
            "must name a step or relation",
        ),
        (
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, id=123, kinds=[\"fn\"]); emit o subject file key(span);",
            "must name a column",
        ),
        (
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, id=\"\", kinds=[\"fn\"]); emit o subject file key(span);",
            "must not be empty",
        ),
        (
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, kinds=[\"fn\"], extra=\"x\"); emit o subject file key(span);",
            "unknown argument `extra`",
        ),
        (
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, from=r, kinds=[\"fn\"]); emit o subject file key(span);",
            "duplicate argument `from`",
        ),
    ];
    for (source, expected_substring) in invalid_cases {
        let error = parser()
            .read(source.into())
            .expect_err("invalid syntax_path must be refused");
        assert!(
            matches!(&error, SyntaxError::Unreadable { message, .. } if message.to_string().contains(expected_substring)),
            "expected `{expected_substring}` in `{error}` for `{source}`"
        );
    }
}

#[test]
fn syntax_path_deduplicates_repeated_kinds_within_one_expansion() {
    use crate::{Columns, Expression, SourceReference};

    let source = concat!(
        "let roots = select id from \"syntax-tree\" where kind = \"impl\";\n",
        "let out = syntax_path(from=roots, kinds=[\"path-type\", \"path\", \"path-type\"]);\n",
        "emit out subject file key(span);",
    );
    let parsed = parser()
        .read(source.into())
        .expect("repeated kinds desugar cleanly");
    let step_names: Vec<&str> = parsed
        .steps
        .iter()
        .map(|step| crate::program::service::spelling(&step.name.0))
        .collect();
    assert_eq!(
        step_names,
        [
            "roots",
            "__syntax_path_out_0_edge",
            "__syntax_path_out_0_kind",
            "__syntax_path_out_0_node",
            "__syntax_path_out_1_edge",
            "__syntax_path_out_1_kind",
            "__syntax_path_out_1_node",
            "__syntax_path_out_2_edge",
            "out",
        ]
    );
    let Expression::Select(reused_kind) = &parsed.steps[2].expression else {
        panic!("kind step must be a select");
    };
    let Columns::Listed(cols) = &reused_kind.columns else {
        panic!("kind step must list columns");
    };
    assert_eq!(
        cols.len(),
        4,
        "reused final kind scan must project full columns (id, file, span, text)"
    );
    let Expression::Select(final_join) = &parsed.steps[8].expression else {
        panic!("final step must be a select");
    };
    assert!(matches!(
        &final_join.join,
        crate::Joining::Joined(join)
            if matches!(&join.source.reference, SourceReference::Step(step) if crate::program::service::spelling(&step.0) == "__syntax_path_out_0_kind")
    ));
}

#[test]
fn syntax_path_supports_text_relation_from_self_shadowing_and_import_shadowing() {
    use crate::{Expression, SourceReference};

    let from_relation = "let out = syntax_path(from=\"syntax-tree\", kinds=[\"fn\"]);\nemit out subject file key(span);";
    let parsed_rel = parser()
        .read(from_relation.into())
        .expect("from=\"relation\" text literal desugars cleanly");
    let Expression::Select(edge) = &parsed_rel.steps[0].expression else {
        panic!("edge step must be a select");
    };
    assert!(matches!(
        &edge.from.reference,
        SourceReference::Relation(rel) if crate::program::service::spelling(rel) == "syntax-tree"
    ));

    let self_shadow = concat!(
        "let x = select id from \"syntax-tree\" where kind = \"mod\";\n",
        "let x = syntax_path(from=x, kinds=[\"block\", \"fn\"]);\n",
        "emit x subject file key(span);",
    );
    let parsed_shadow = parser()
        .read(self_shadow.into())
        .expect("self-shadowing let x = syntax_path(from=x, ...) desugars cleanly");
    let Expression::Select(first_edge) = &parsed_shadow.steps[1].expression else {
        panic!("first edge step must be a select");
    };
    assert_eq!(
        Option::<StepIdentity>::from(parsed_shadow.steps[0].name.1),
        match &first_edge.from.reference {
            SourceReference::Step(step) => Option::<StepIdentity>::from(step.1),
            SourceReference::Relation(_) => None,
        },
        "first hop must bind to the prior `x`, not the new output `x`"
    );
    assert_eq!(
        Option::<StepIdentity>::from(parsed_shadow.emit.step.1),
        Option::<StepIdentity>::from(parsed_shadow.steps.last().expect("last step").name.1),
        "emit must bind to the shadowed output `x`"
    );

    let import_shadow = concat!(
        "import syntax_path from \"custom/path\";\n",
        "let out = syntax_path(from=\"syntax-tree\", kinds=[]);\n",
        "emit out subject file key(span);",
    );
    let parsed_import = parser()
        .read(import_shadow.into())
        .expect("import syntax_path shadows built-in desugaring");
    assert_eq!(parsed_import.steps.len(), 1);
    assert!(matches!(
        &parsed_import.steps[0].expression,
        Expression::Call(call) if crate::program::service::spelling(&call.name) == "syntax_path"
    ));
}

#[test]
fn syntax_path_desugars_in_fragments_including_parameter_from_and_located_errors() {
    use crate::{Expression, QuerySourceId, QueryView, SourceReference};

    let fragment_src = concat!(
        "input roots: relation<id: node>;\n",
        "output relation<from: node, id: node, file: file, span: span, text: symbol>;\n",
        "let found = syntax_path(from=$roots, kinds=[\"block\", \"fn\"]);\n",
        "return found;",
    );
    let id = QuerySourceId::from(QueryView::from("walk_param"));
    let parsed = parser()
        .read_fragment(&id, fragment_src.into())
        .expect("fragment syntax_path with from=$roots desugars cleanly");
    let Expression::Select(edge) = &parsed.steps[0].expression else {
        panic!("first step must be edge select");
    };
    assert!(matches!(
        &edge.from.reference,
        SourceReference::Step(step) if crate::program::service::spelling(&step.0) == "roots"
    ));

    let bad_fragment = concat!(
        "input roots: relation<id: node>;\n",
        "output relation<from: node, id: node, file: file, span: span, text: symbol>;\n",
        "let found = syntax_path(from=$roots, kinds=[]);\n",
        "return found;",
    );
    let err = parser()
        .read_fragment(&id, bad_fragment.into())
        .expect_err("invalid syntax_path in fragment returns SyntaxError::Located");
    assert!(matches!(
        err,
        SyntaxError::Located { origin, message }
            if origin.source_id == id && message.to_string().contains("must not be empty")
    ));
}

#[test]
fn repeated_syntax_path_preserves_handwritten_projections_and_join_keys() {
    use crate::{Expression, Joining};
    let read = |source: &'static str| {
        parser()
            .read(source.into())
            .expect("valid syntax path input")
    };
    let expanded = read(include_str!(
        "../../tests/fixtures/program_text/syntax_path/desugared.ryoql"
    ));
    let explicit = read(include_str!(
        "../../tests/fixtures/program_text/syntax_path/handwritten.ryoql"
    ));
    assert_eq!(expanded.steps.len(), 9);
    assert_eq!(expanded.steps.len(), explicit.steps.len());
    for (index, (left, right)) in expanded.steps.iter().zip(&explicit.steps).enumerate() {
        let (Expression::Select(actual), Expression::Select(wanted)) =
            (&left.expression, &right.expression)
        else {
            panic!("unexpanded path at step {index}")
        };
        assert_eq!(actual.columns, wanted.columns, "projection at step {index}");
        match (&actual.join, &wanted.join) {
            (Joining::Alone, Joining::Alone) => {}
            (Joining::Joined(found), Joining::Joined(reference)) => {
                assert_eq!(found.on, reference.on, "join keys at step {index}");
            }
            _ => panic!("missing or extra join at step {index}"),
        }
    }
    assert_eq!(expanded.emit.subject, explicit.emit.subject);
    assert_eq!(expanded.emit.key, explicit.emit.key);
}

#[test]
fn root_program_balances_a_complete_read_and_a_missing_emit() {
    let kit = instrumentation::recording::Recorder::default();
    let reader = crate::cases::grammar(kit.clone());
    let program = reader
        .program(&mut winnow::stream::LocatingSlice::new(crate::cases::ROOT))
        .expect("complete root");
    assert_eq!(program.steps.len(), 1);
    assert!(matches!(
        reader.program(&mut winnow::stream::LocatingSlice::new(
            "let hits=select * from \"function\";"
        )),
        Err(winnow::error::ErrMode::Cut(_))
    ));
    let snapshot = kit.snapshot().expect("balanced parser spans");
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = &thread.points["ryo_ryoql::program_text::service::program"];
    assert_eq!(point.calls, 2);
}

/// Distinguish original assignment from rebinding after syntax path expansion.
struct MarkBindings;
impl crate::program::interface::StepIdentities for MarkBindings {
    fn assign_root(
        &self,
        steps: &mut [crate::LetStep],
        emit: &mut crate::StepName,
        observations: &mut [crate::WrittenObservation],
    ) {
        assert_eq!(observations, []);
        let base = if steps.len() == 1 {
            100_u64
        } else {
            assert_eq!(emit.1, crate::StepIdentified::Assigned(100_u64.into()));
            200_u64
        };
        emit.1 = crate::StepIdentified::Assigned(base.into());
    }
    fn assign_fragment(&self, steps: &mut [crate::LetStep], result: &mut crate::StepName) {
        let base = if steps.len() == 1 {
            300_u64
        } else {
            assert_eq!(result.1, crate::StepIdentified::Assigned(300_u64.into()));
            400_u64
        };
        result.1 = crate::StepIdentified::Assigned(base.into());
    }
}

#[test]
fn selected_binder_receives_both_original_and_desugared_steps() {
    use crate::{ReadDocuments as _, StepIdentified};
    use instrumentation::Off;
    let reader = crate::ProgramTextService::new(
        crate::ProgramLineService::new(
            crate::QuerySyntaxService::new(crate::QueryTokensService::new(Off), Off),
            crate::QueryTokensService::new(Off),
            Off,
        ),
        MarkBindings,
        Off,
    );
    let root = reader
        .read_program(crate::cases::ROOT.into())
        .expect("single declaration");
    let fragment = reader
        .read_module(crate::cases::FRAGMENT.into())
        .expect("single declaration");
    assert_eq!(root.emit.step.1, StepIdentified::Assigned(100_u64.into()));
    assert_eq!(
        fragment.result.step.1,
        StepIdentified::Assigned(300_u64.into())
    );

    let root_text = r#"let out = syntax_path(from="syntax-tree", kinds=["fn"]); emit out subject file key(span);"#;
    let fragment_text = concat!(
        "output relation<id: node>; ",
        r#"let out = syntax_path(from="syntax-tree", kinds=["fn"]); return out;"#,
    );
    let expanded_root = reader
        .read_program(root_text.into())
        .expect("expanded root");
    let expanded_fragment = reader
        .read_module(fragment_text.into())
        .expect("expanded fragment");
    assert_eq!(expanded_root.steps.len(), 3);
    assert_eq!(expanded_fragment.steps.len(), 3);
    assert_eq!(
        expanded_root.emit.step.1,
        StepIdentified::Assigned(200_u64.into())
    );
    assert_eq!(
        expanded_fragment.result.step.1,
        StepIdentified::Assigned(400_u64.into())
    );
}

/// Assemble previously parsed statements from single-character document markers.
struct StatementMarkers {
    root: crate::WrittenProgram,
    module: crate::FragmentProgram,
}
impl
    crate::program_line::interface::ProgramLines<
        winnow::stream::LocatingSlice<&str>,
        winnow::error::ErrMode<winnow::error::ContextError>,
    > for StatementMarkers
{
    fn line(
        &self,
        input: &mut winnow::stream::LocatingSlice<&str>,
    ) -> winnow::ModalResult<crate::program_line::types::ProgramLine> {
        use crate::program_line::types::ProgramLine;
        use winnow::stream::Stream as _;
        Ok(match input.next_token() {
            Some('s') => ProgramLine::Step(self.root.steps[0].clone()),
            Some('e') => ProgramLine::Emit(self.root.emit.clone()),
            other => panic!("unexpected root marker {other:?}"),
        })
    }
    fn fragment_line(
        &self,
        input: &mut winnow::stream::LocatingSlice<&str>,
    ) -> winnow::ModalResult<crate::program_line::types::FragmentLine> {
        use crate::program_line::types::FragmentLine;
        use winnow::stream::Stream as _;
        Ok(match input.next_token() {
            Some('o') => FragmentLine::Output {
                signature: self.module.output.clone(),
                span: self.module.output_span,
            },
            Some('s') => FragmentLine::Step(self.module.steps[0].clone()),
            Some('r') => FragmentLine::Return(self.module.result.clone()),
            other => panic!("unexpected module marker {other:?}"),
        })
    }
}

#[test]
fn document_assembly_uses_the_selected_statement_reader() {
    use crate::ReadDocuments as _;
    use instrumentation::Off;
    let standard = crate::cases::grammar(Off);
    let root = standard
        .read_program(crate::cases::ROOT.into())
        .expect("fixture root");
    let module = standard
        .read_module(crate::cases::FRAGMENT.into())
        .expect("fixture fragment");
    let reader = crate::ProgramTextService::new(
        StatementMarkers {
            root: root.clone(),
            module: module.clone(),
        },
        crate::ProgramIdentityService::new(Off),
        Off,
    );
    assert_eq!(
        reader.read_program("s e".into()).expect("marker root"),
        root
    );
    assert_eq!(
        reader.read_module("o s r".into()).expect("marker fragment"),
        module
    );
}
