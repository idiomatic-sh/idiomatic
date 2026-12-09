//! Real source checks, origin projection and recording across admission services.
use super::{errors::CheckError, interface::Check as _};
use crate::cases::{Environment, FRAGMENT, IMPORT, ROOT, catalog, checker, request, span};
use crate::parse::service::{ParseService, fragments};
use crate::{
    Attribution, NamedRelationSchema, ParameterType, Parse as _, RefusedQuery, RuleText,
    SyntaxService,
};
use instrumentation::{Off, recording::Recorder};
#[test]
fn check_parsed_equals_check_and_reads_only_the_root() {
    let kit = Recorder::default();
    let parser = ParseService::new(
        SyntaxService::<Environment<Recorder>>::new(kit.clone()),
        kit.clone(),
    );
    let check = checker(kit.clone());
    let modules = catalog(&[("fragment", FRAGMENT)]);
    let parsed = parser.modules(&modules).expect("fragment");
    assert_eq!(fragments(&parsed).len(), 1);
    let raw = request(IMPORT, &modules);
    let from_bundle = check.check(raw.clone()).expect("valid imported root");
    let from_parsed = check
        .check_parsed(raw, &parsed)
        .expect("same parsed module");
    assert_eq!(from_bundle, from_parsed);
    assert_eq!(from_parsed.source.to_string(), "<query>");
    assert_eq!(
        from_parsed,
        checker(Off).check(request(IMPORT, &modules)).expect("Off")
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
        skipped.as_slice(),
        [crate::RuleProgram::Unread(_)]
    ));
    let snapshot = kit.snapshot().expect("balanced nested spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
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
    let check = checker(Off);
    let raw = format!("param p: set<>; {ROOT}");
    let error = check
        .check(request(&raw, &catalog(&[])))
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
        .check(request(&root_with_path, &catalog(&[])))
        .expect("root accepts path");
    assert_eq!(checked.parameters[0].kind, ParameterType::Text);
    let fragment = format!("param p: path; {FRAGMENT}");
    let fragment_error = check
        .check(request(IMPORT, &catalog(&[("fragment", &fragment)])))
        .expect_err("fragment rejects path");
    assert!(
        fragment_error
            .to_string()
            .contains("unsupported fragment parameter type `path`")
    );
}
#[test]
fn conflicting_named_schemas_are_checked_at_lookup_after_parsing_and_linking() {
    let check = checker(Off);
    let named = |kind| NamedRelationSchema {
        name: "custom".to_owned().into(),
        columns: vec![ryo_table::ShapeColumn {
            name: "x".to_owned().into(),
            kind,
        }],
    };
    let columns = [
        named(ryo_table::CellKind::File),
        named(ryo_table::CellKind::Span),
    ];
    for (root, expected) in [
        (ROOT, None),
        ("broken", Some("at byte")),
        (
            "let hits=select * from \"nothing\"; emit hits subject file key(file);",
            Some("no relation named `nothing`"),
        ),
    ] {
        let mut req = request(root, &catalog(&[]));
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
    let mut req = request(root, &catalog(&[]));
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
    assert_eq!(location, span(0, root.len()));
}

#[test]
fn front_refusals_distinguish_unreadable_source_from_missing_relation() {
    let check = checker(Off);
    for (root, syntax) in [
        ("let h=;", true),
        (
            "let h=select * from \"absent\"; emit h subject file key(file);",
            false,
        ),
    ] {
        let error = check
            .check(request(root, &catalog(&[])))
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
    let modules = catalog(&[]);
    let hosted = ryo_relations::HostedRelation {
        name: "host.placed".to_owned().into(),
        columns: Vec::new(),
    };
    let named = NamedRelationSchema {
        name: "request.placed".to_owned().into(),
        columns: vec![ryo_table::ShapeColumn {
            name: "where".to_owned().into(),
            kind: ryo_table::CellKind::Span,
        }],
    };
    let mut raw = request(ROOT, &modules);
    raw.hosted.push(hosted.clone());
    raw.named.push(named.clone());
    let checked = checker(Off).check(raw).expect("admitted root");
    assert_eq!(checked.hosted, [hosted]);
    assert_eq!(checked.named, [named]);
    assert_eq!(checked.source.to_string(), "<query>");
    assert_eq!(
        checked.root,
        crate::Syntax::read(&crate::cases::parser(), ROOT.into()).expect("written root")
    );
}

/// Each row retains the historical request, complete transported error, source and byte range.
const CAPTURE: &str =
    include_str!("../../tests/fixtures/check/django/controls/front-refusals.capture");

#[test]
fn front_refusal_rows() {
    let subject = checker(Off);
    assert_eq!(CAPTURE.lines().count(), 14);
    for row in CAPTURE.lines() {
        let columns: Vec<_> = row.split('\t').collect();
        let [name, root, fragment, display, source, start, end] = columns.as_slice() else {
            panic!("invalid captured refusal: {row}");
        };
        let modules = if fragment.is_empty() {
            catalog(&[])
        } else {
            catalog(&[("fragment", fragment)])
        };
        let start = start.parse().expect("captured starting byte");
        let end = end.parse().expect("captured ending byte");
        let error = subject.check(request(root, &modules)).expect_err(name);
        assert_eq!(error.to_string(), *display, "{name}");
        let refused = RefusedQuery::from(error);
        crate::cases::check_span(refused.span, span(start, end), name);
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
    let subject = checker(Off);
    let single = "let roots = select id from \"syntax-tree\" where kind = \"mod\";\nlet out = syntax_path(from=roots, kinds=[\"fn\"]);\nemit out subject file key(span);";
    let checked = subject
        .check(request(single, &catalog(&[])))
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
        [
            ryo_operators::OperatorName::Select,
            ryo_operators::OperatorName::Join,
        ]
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
        .check(request(multi, &catalog(&[])))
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
        .check(request(root, &catalog(&[("walk_path", fragment)])))
        .expect("syntax_path inside an imported fragment passes front check");
    assert_eq!(checked_fragment.linked.steps.len(), 7);

    let refused = subject
        .check(request(
            "let r = select id from \"syntax-tree\"; let o = syntax_path(from=r, kinds=[]); emit o subject file key(span);",
            &catalog(&[]),
        ))
        .expect_err("empty kinds list is refused through Check::check");
    assert!(matches!(
        refused,
        CheckError::Located { error, .. } if matches!(*error, CheckError::Syntax { .. })
    ));
}
