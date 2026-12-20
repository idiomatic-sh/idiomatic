//! Real source checks, origin projection and recording across admission services.
use super::errors::CheckError;
use super::interface::CheckServicePort as _;
use crate::cases_test as cases;
use crate::cases_test::FRAGMENT;
use crate::cases_test::IMPORT;
use crate::cases_test::ROOT;
use crate::check::types::BoundObservationInput;
use crate::check::types::NamedRelationSchema;
use crate::check::types::RefusedQuery;
use crate::check::types::{CallBinding, CheckCatalogs, InputChecks, ModuleChecks};
use crate::kind_conditions::interface::KindConditionsServicePort;
use crate::linking::errors::LinkingError;
use crate::linking::interface::LinkingServicePort;
use crate::linking::types::{ImportTarget, LinkedCall};
use crate::parse::interface::ParseServicePort as _;
use crate::parse::types::RuleText;
use crate::program::types::{ImportDeclaration, WrittenProgram};
use crate::query_tokens::types::{QuerySourceId, QuerySpan, QueryTraceSite};

use crate::query_syntax::types::Expression;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::QueryView;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use crate::ryo_ql_syntax::schema::CatalogIdentity;
use crate::ryo_ql_syntax::types::ParameterType;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::StepScope;
use ryo_relations::description::types::HostedRelation;
use ryo_table::table::types::CellKind;
use std::collections::hash_map::DefaultHasher;
use std::hash::Hash as _;
use std::hash::Hasher as _;

#[test]
fn check_parsed_equals_check_and_reads_only_the_root() {
    let kit = Recorder::default();
    let parser = crate::factory::new(
        crate::ryo_ql_syntax::factory::new(cases::grammar(kit.clone()), kit.clone()),
        kit.clone(),
    );
    let check = cases::checker(kit.clone());
    let modules = cases::catalog(&[("fragment", FRAGMENT)]);
    let parsed = parser.modules(&modules).expect("fragment");
    assert_eq!(parsed.as_ref().0.len(), 1);
    let raw = cases::request(IMPORT, &modules);
    let from_bundle = check.check(raw.clone()).expect("valid imported root");
    let from_parsed = check
        .check_parsed(raw, &parsed)
        .expect("same parsed module");
    assert_eq!(from_bundle, from_parsed);
    assert_eq!(from_parsed.source.to_string(), "<query>");
    assert_eq!(
        from_parsed,
        cases::checker(Off)
            .check(cases::request(IMPORT, &modules))
            .expect("Off")
    );
    let Attribution::Located(origin) = check.locate(&from_parsed, "node".into()) else {
        panic!("missing comparison attribution");
    };
    assert_eq!(origin.source_id.to_string(), "fragment");
    assert_eq!(
        FRAGMENT
            .get(usize::from(origin.span.start)..usize::from(origin.span.end))
            .expect("parser returned valid UTF-8 source boundaries")
            .trim_end(),
        "kind=\"node\""
    );
    assert_eq!(
        check.summary(&from_parsed).relations[0].as_ref(),
        "function"
    );
    let skipped = parser.rules(&[&RuleText::Missing]);
    assert!(matches!(
        skipped.0.as_slice(),
        [crate::parse::types::RuleProgram::Unread(_)]
    ));
    let snapshot = kit.snapshot().expect("balanced nested spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryoql.check.summary"].calls, 1);
    for name in [
        "ryoql.parse.modules",
        "ryoql.parse.rules",
        "ryoql.syntax.read",
        "ryoql.syntax.fragment",
        "ryoql.syntax.bundle",
        "ryoql.syntax.root",
        "ryoql.check",
        "ryoql.check.parsed",
        "ryoql.check.link",
        "ryoql.check.inputs",
        "ryoql.check.validate",
        "ryoql.check.locate",
        "ryoql.check.summary",
    ] {
        assert!(points[name].calls > 0, "{name}");
    }
    assert_eq!(
        (
            points["ryoql.syntax.root"].calls,
            points["ryoql.syntax.fragment"].calls
        ),
        (2, 2)
    );
}

#[test]
fn parameter_types_use_the_vocabulary_of_the_declaring_document() {
    let check = cases::checker(Off);
    let raw = format!("param p: set<>; {ROOT}");
    let error = check
        .check(cases::request(&raw, &cases::catalog(&[])))
        .expect_err("invalid root parameter");
    let CheckError::Invalid {
        message,
        span: location,
    } = error
    else {
        panic!("unexpected error: {error}");
    };
    assert_eq!(message.to_string(), "no parameter type `set<>`");
    assert_eq!(
        raw.get(usize::from(location.start)..usize::from(location.end))
            .expect("parser returned valid UTF-8 source boundaries")
            .trim_end(),
        "param p: set<>;"
    );
    let root_with_path = format!("param p: path; {ROOT}");
    let checked = check
        .check(cases::request(&root_with_path, &cases::catalog(&[])))
        .expect("root accepts path");
    assert_eq!(checked.parameters[0].kind, ParameterType::Text);
    let fragment = format!("param p: path; {FRAGMENT}");
    let fragment_error = check
        .check(cases::request(
            IMPORT,
            &cases::catalog(&[("fragment", &fragment)]),
        ))
        .expect_err("fragment rejects path");
    assert!(
        fragment_error
            .to_string()
            .contains("unsupported fragment parameter type `path`")
    );
}
#[test]
fn conflicting_named_schemas_are_checked_at_lookup_after_parsing_and_linking() {
    let check = cases::checker(Off);
    let named = |kind| NamedRelationSchema {
        name: "custom".to_owned().into(),
        columns: vec![ryo_table::table::types::ShapeColumn {
            name: "x".to_owned().into(),
            kind,
        }],
    };
    let columns = [named(CellKind::File), named(CellKind::Span)];
    for (root, expected) in [
        (ROOT, None),
        ("broken", Some("at byte")),
        (
            "let hits=select * from \"nothing\"; emit hits subject file key(file);",
            Some("no relation named `nothing`"),
        ),
    ] {
        let mut req = cases::request(root, &cases::catalog(&[]));
        req.named = columns.to_vec();
        match expected {
            Some(reason) => assert!(
                check
                    .check(req)
                    .expect_err("invalid document")
                    .to_string()
                    .contains(reason)
            ),
            None => {
                assert_eq!(
                    check
                        .check(req)
                        .expect("unused conflicting names")
                        .source
                        .to_string(),
                    "<query>"
                );
            }
        }
    }
    let root = "let hits=select * from \"custom\"; emit hits subject file key(file);";
    let mut req = cases::request(root, &cases::catalog(&[]));
    req.named = vec![columns[0].clone(), columns[0].clone()];
    let result = check
        .check(req.clone())
        .expect("equal declarations coalesce");
    assert_eq!(check.summary(&result).relations[0].as_ref(), "custom");
    req.named = columns.to_vec();
    let error = check
        .check(req)
        .expect_err("incompatible requested schemas");
    let CheckError::Invalid {
        message,
        span: location,
    } = error
    else {
        panic!("unexpected error: {error}");
    };
    assert_eq!(message.to_string(), "incompatible named relation custom");
    assert_eq!(location, crate::cases::span(0, root.len()));
}

#[test]
fn front_refusals_distinguish_unreadable_source_from_missing_relation() {
    let check = cases::checker(Off);
    for (root, syntax) in [
        ("let h=;", true),
        (
            "let h=select * from \"absent\"; emit h subject file key(file);",
            false,
        ),
    ] {
        let error = check
            .check(cases::request(root, &cases::catalog(&[])))
            .expect_err("recorded refusal");
        let CheckError::Located {
            origin,
            error: inner,
        } = error
        else {
            panic!("root owns the failure")
        };
        assert_eq!(origin.source_id.to_string(), "<query>");
        if syntax {
            assert!(
                matches!(*inner, CheckError::Syntax { span, .. } if usize::from(span.start) == 0)
            );
        } else {
            assert!(
                matches!(*inner, CheckError::UnknownRelation { name, .. } if name.as_ref() == "absent")
            );
        }
    }
}

#[test]
fn checked_query_retains_the_original_root_and_caller_schemas() {
    let modules = cases::catalog(&[]);
    let hosted = HostedRelation {
        name: "host.placed".to_owned().into(),
        columns: Vec::new(),
    };
    let named = NamedRelationSchema {
        name: "request.placed".to_owned().into(),
        columns: vec![ryo_table::table::types::ShapeColumn {
            name: "where".to_owned().into(),
            kind: CellKind::Span,
        }],
    };
    let mut raw = cases::request(ROOT, &modules);
    raw.hosted.push(hosted.clone());
    raw.named.push(named.clone());
    let checked = cases::checker(Off).check(raw).expect("admitted root");
    assert_eq!(checked.hosted, [hosted]);
    assert_eq!(checked.named, [named]);
    assert_eq!(checked.source.to_string(), "<query>");
    assert_eq!(
        checked.root,
        RyoQlSyntaxServicePort::read(&cases::parser(), ROOT.into()).expect("written root")
    );
}

/// Each row retains the historical request, complete transported error, source and byte range.
const CAPTURE: &str =
    include_str!("../../tests/fixtures/check/django/controls/front-refusals.capture");

#[test]
fn front_refusal_rows() {
    let subject = cases::checker(Off);
    assert_eq!(CAPTURE.lines().count(), 14);
    for row in CAPTURE.lines() {
        let columns: Vec<_> = row.split('\t').collect();
        let [name, root, fragment, display, source, start, end] = columns.as_slice() else {
            panic!("invalid captured refusal: {row}");
        };
        let modules = if fragment.is_empty() {
            cases::catalog(&[])
        } else {
            cases::catalog(&[("fragment", fragment)])
        };
        let start = start.parse().expect("captured starting byte");
        let end = end.parse().expect("captured ending byte");
        let error = subject
            .check(cases::request(root, &modules))
            .expect_err(name);
        assert_eq!(error.to_string(), *display, "{name}");
        let refused = RefusedQuery::from(error);
        crate::cases::check_span(refused.span, crate::cases::span(start, end), name);
        match refused.origin {
            Attribution::Located(origin) => {
                assert_eq!(origin.source_id.to_string(), *source, "{name}");
            }
            Attribution::Unlocated => assert!(source.is_empty(), "{name}"),
        }
    }
}

#[test]
fn syntax_path_passes_front_check_summary_locate_and_fragment_expansion() {
    let subject = cases::checker(Off);
    let single = "let roots = select id from \"syntax-tree\" where kind = \"mod\";\nlet out = syntax_path(from=roots, kinds=[\"fn\"]);\nemit out subject file key(span);";
    let checked = subject
        .check(cases::request(single, &cases::catalog(&[])))
        .expect("single-step syntax_path passes front check");
    let summary = subject.summary(&checked);
    assert_eq!(
        summary
            .relations
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>(),
        ["syntax-tree", "syntax-child"]
    );
    assert_eq!(
        summary.operators,
        [OperatorName::Select, OperatorName::Join,]
    );
    assert!(matches!(
        subject.locate(&checked, "fn".into()),
        Attribution::Located(_)
    ));

    let multi = concat!(
        "let traits = select id from \"syntax-tree\" where kind = \"trait\";\n",
        "let bounds = syntax_path(from=traits, kinds=[\"assoc-item-list\", \"type-alias\", \"type-bound-list\", \"type-bound\"]);\n",
        "emit bounds subject file key(span);",
    );
    let checked_multi = subject
        .check(cases::request(multi, &cases::catalog(&[])))
        .expect("multi-step syntax_path passes front check");
    assert_eq!(checked_multi.linked.steps.len(), 13);
    assert!(matches!(
        subject.locate(&checked_multi, "type-bound".into()),
        Attribution::Located(_)
    ));

    let fragment = concat!(
        "input roots: relation<id: node>;\n",
        "output relation<from: node, id: node, file: file, span: span, text: symbol>;\n",
        "let found = syntax_path(from=roots, kinds=[\"block\", \"fn\"]);\n",
        "return found;",
    );
    let root = concat!(
        "import walk from \"walk_path\";\n",
        "let roots = select id from \"syntax-tree\" where kind = \"mod\";\n",
        "let hits = walk(roots=roots);\n",
        "emit hits subject file key(span);",
    );
    let checked_fragment = subject
        .check(cases::request(
            root,
            &cases::catalog(&[("walk_path", fragment)]),
        ))
        .expect("syntax_path inside an imported fragment passes front check");
    assert_eq!(checked_fragment.linked.steps.len(), 7);

    let refused = subject
        .check(cases::request(
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, kinds=[]); emit o subject file key(span);",
            &cases::catalog(&[]),
        ))
        .expect_err("empty kinds list is refused through CheckServicePort::check");
    assert!(matches!(
        refused,
        CheckError::Located { error, .. } if matches!(*error, CheckError::Syntax { .. })
    ));
}

#[test]
fn syntax_path_matches_hand_written_syntax_child_chain_and_parameter_from_in_fragment() {
    let subject = cases::checker(Off);
    let sugar = concat!(
        "let traits = select id from \"syntax-tree\" where kind = \"trait\";\n",
        "let bounds = syntax_path(from=traits, kinds=[\"assoc-item-list\", \"type-bound\"]);\n",
        "emit bounds subject file key(span);",
    );
    let manual = concat!(
        "let traits = select id from \"syntax-tree\" where kind = \"trait\";\n",
        "let __syntax_path_bounds_0_edge = select s.id as from, e.child as id from traits as s join \"syntax-child\" as e on s.id = e.parent;\n",
        "let __syntax_path_bounds_0_kind = select id from \"syntax-tree\" where kind = \"assoc-item-list\";\n",
        "let __syntax_path_bounds_0_node = select p.from as from, n.id as id from __syntax_path_bounds_0_edge as p join __syntax_path_bounds_0_kind as n on p.id = n.id;\n",
        "let __syntax_path_bounds_1_edge = select s.from as from, e.child as id from __syntax_path_bounds_0_node as s join \"syntax-child\" as e on s.id = e.parent;\n",
        "let __syntax_path_bounds_1_kind = select id, file, span, text from \"syntax-tree\" where kind = \"type-bound\";\n",
        "let bounds = select p.from as from, n.id as id, n.file as file, n.span as span, n.text as text from __syntax_path_bounds_1_edge as p join __syntax_path_bounds_1_kind as n on p.id = n.id;\n",
        "emit bounds subject file key(span);",
    );
    let checked_sugar = subject
        .check(cases::request(sugar, &cases::catalog(&[])))
        .expect("sugar query checks cleanly");
    let checked_manual = subject
        .check(cases::request(manual, &cases::catalog(&[])))
        .expect("manual query checks cleanly");
    assert_eq!(
        checked_sugar.linked.steps.len(),
        checked_manual.linked.steps.len()
    );
    for (left, right) in checked_sugar
        .linked
        .steps
        .iter()
        .zip(&checked_manual.linked.steps)
    {
        assert_eq!(left.name, right.name);
        match (&left.expression, &right.expression) {
            (Expression::Select(left_sel), Expression::Select(right_sel)) => {
                assert_eq!(left_sel.columns, right_sel.columns);
                assert_eq!(left_sel.from.reference, right_sel.from.reference);
                assert_eq!(left_sel.from.alias, right_sel.from.alias);
                assert_eq!(left_sel.filters.len(), right_sel.filters.len());
                assert_eq!(
                    matches!(
                        left_sel.join,
                        crate::query_syntax::types::Joining::Joined(_)
                    ),
                    matches!(
                        right_sel.join,
                        crate::query_syntax::types::Joining::Joined(_)
                    )
                );
            }
            _ => panic!("desugared and manual steps must both be selects"),
        }
    }
    let summary_sugar = subject.summary(&checked_sugar);
    let summary_manual = subject.summary(&checked_manual);
    assert_eq!(summary_sugar.relations, summary_manual.relations);
    assert_eq!(summary_sugar.operators, summary_manual.operators);

    let param_fragment = concat!(
        "input roots: relation<id: node>;\n",
        "output relation<from: node, id: node, file: file, span: span, text: symbol>;\n",
        "let found = syntax_path(from=$roots, kinds=[\"block\", \"fn\"]);\n",
        "return found;",
    );
    let root = concat!(
        "import walk from \"walk_param\";\n",
        "let roots = select id from \"syntax-tree\" where kind = \"mod\";\n",
        "let hits = walk(roots=roots);\n",
        "emit hits subject file key(span);",
    );
    let checked_param = subject
        .check(cases::request(
            root,
            &cases::catalog(&[("walk_param", param_fragment)]),
        ))
        .expect("fragment syntax_path with from=$roots passes full front check");
    assert_eq!(checked_param.linked.steps.len(), 7);
}

#[test]
fn catalog_identity_uses_deterministic_precomputed_content_digest() {
    let first = cases::catalog(&[(
        "a",
        "output relation<id: node>; let x = select id from \"syntax-tree\"; return x;",
    )]);
    let second = cases::catalog(&[(
        "a",
        "output relation<id: node>; let x = select id from \"syntax-tree\"; return x;",
    )]);
    let different = cases::catalog(&[(
        "a",
        "output relation<id: node>; let y = select id from \"syntax-tree\"; return y;",
    )]);

    let id_first = CatalogIdentity::from(&first);
    let id_second = CatalogIdentity::from(&second);
    let id_different = CatalogIdentity::from(&different);

    assert_eq!(id_first, id_second);
    assert_ne!(id_first, id_different);

    let hash_of = |value: &CatalogIdentity| {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    };
    assert_eq!(hash_of(&id_first), hash_of(&id_second));
    assert_ne!(hash_of(&id_first), hash_of(&id_different));
}

struct EmitOriginLocator;
impl KindConditionsServicePort for EmitOriginLocator {
    fn located(&self, program: &WrittenProgram, _: QueryView<'_>) -> Attribution {
        program.emit_origin.clone()
    }
}

#[test]
fn checker_uses_the_selected_locator_input_and_validation_services() {
    let recording = Recorder::default();
    let check = crate::check::factory::new(
        crate::ryo_ql_syntax::factory::new(cases::grammar(Off), Off),
        CheckCatalogs {
            catalog: cases::relations(Off),
            operators: cases::operators(Off),
            operation_shapes: crate::operation_shapes::factory::new(cases::operators(Off), Off),
        },
        InputChecks {
            conditions: EmitOriginLocator,
            inputs: crate::observation_inputs::factory::new(recording.clone()),
            validation: crate::validation::factory::new(
                cases::relations(Off),
                cases::operators(Off),
                recording.clone(),
            ),
        },
        ModuleChecks {
            checking: crate::checking::factory::new(Off),
            expanding: cases::expansion(Off),
            linking: crate::linking::factory::new(Off),
            rooting: crate::rooting::factory::new(cases::operators(Off), Off),
        },
        CallBinding {
            binding: crate::fragment_binding::factory::new(Off),
            remapping: crate::remapping::factory::new(Off),
        },
        Off,
    );
    let mut input = cases::request(ROOT, &cases::catalog(&[]));
    input.observations.push(BoundObservationInput {
        name: "observed".to_owned().into(),
        columns: Vec::new(),
        scope: StepScope::PerFile,
    });
    let query = check
        .check(input)
        .expect("plain root with an observation input");
    assert!(matches!(query.linked.emit_origin, Attribution::Located(_)));
    assert_eq!(
        check.locate(&query, "missing".into()),
        query.linked.emit_origin
    );
    let snapshot = recording.snapshot().expect("balanced output check");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_ryoql::observation_inputs::service::validate_local_input"].calls,
        1
    );
    assert_eq!(points["ryoql.check.validate"].calls, 1);
    assert_eq!(
        points["ryo_ryoql::validation::service::check_program_outputs"].calls,
        1
    );
}

struct Redirect<L>(L, RedirectPhase);
enum RedirectPhase {
    Resolution,
    Invocation,
}
impl<L: LinkingServicePort> LinkingServicePort for Redirect<L> {
    fn resolve_import(&self, source: &QuerySourceId, import: &ImportDeclaration) -> ImportTarget {
        if matches!(self.1, RedirectPhase::Resolution) && import.module.as_ref() == "fragment" {
            ImportTarget {
                span: import.span,
                target: Ok(QuerySourceId::from(QueryView::from("replacement"))),
            }
        } else {
            self.0.resolve_import(source, import)
        }
    }
    fn link_call(
        &self,
        source: &QuerySourceId,
        import: &ImportTarget,
        span: QuerySpan,
        parents: &[QueryTraceSite],
    ) -> Result<LinkedCall, LinkingError> {
        let mut linked = self.0.link_call(source, import, span, parents)?;
        if matches!(self.1, RedirectPhase::Invocation) {
            linked.target = QuerySourceId::from(QueryView::from("replacement"));
        }
        Ok(linked)
    }
}
#[test]
fn selected_linker_routes_validation_expansion_and_cycle_detection() {
    let catalog = cases::catalog(&[("replacement", FRAGMENT)]);
    let normal = cases::checker(Off);
    let failure = normal
        .check(cases::request(IMPORT, &catalog))
        .expect_err("original id absent");
    assert!(failure.to_string().contains("fragment"));
    let redirected = cases::checker_with_linker(
        Off,
        Redirect(crate::linking::factory::new(Off), RedirectPhase::Resolution),
    );
    let linked = redirected
        .check(cases::request(IMPORT, &catalog))
        .expect("caller selected target");
    let origin = linked
        .linked
        .step_origins
        .values()
        .next()
        .expect("fragment step");
    assert_eq!(origin.source_id.as_ref(), "replacement");
    let cycle = cases::catalog(&[(
        "replacement",
        &format!("import recursive from \"fragment\"; {FRAGMENT}"),
    )]);
    let error = redirected
        .check(cases::request(IMPORT, &cycle))
        .expect_err("redirected cycle");
    assert!(error.to_string().contains("cycle"));
    let missing = redirected
        .check(cases::request(IMPORT, &cases::catalog(&[])))
        .expect_err("new bundle has no replacement");
    assert!(missing.to_string().contains("replacement"));
}

#[test]
fn invocation_cannot_switch_to_an_unchecked_module_after_validation() {
    let catalog = cases::catalog(&[("fragment", FRAGMENT), ("replacement", FRAGMENT)]);
    let checker = cases::checker_with_linker(
        Off,
        Redirect(crate::linking::factory::new(Off), RedirectPhase::Invocation),
    );
    let error = checker
        .check(cases::request(IMPORT, &catalog))
        .expect_err("target was changed after validation");
    assert!(
        error
            .to_string()
            .contains("invocation target differs from resolved import")
    );
}
