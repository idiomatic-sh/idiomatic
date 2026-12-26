//! Structural admission is closed over both provider vocabularies.
use super::interface::PatternPlanServicePort;
use super::types::{CaptureMode, Navigation, PatternFault, Seal};
use instrumentation::Off;
use ryo_relations::description::types::{
    FieldWord, FixedName, GrammarClosure, KindVocabulary, KindWord, LanguageName,
};
use ryo_ryoql::pattern::types::PatternLibrary;

fn patterns(_: Off, _: Off) -> impl PatternPlanServicePort {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    crate::factory::new(
        ryo_ryoql::factory::new(tokens, PatternLibrary::default(), Off),
        Off,
    )
}

fn patterns_with_library(_: Off, _: Off, library: PatternLibrary) -> impl PatternPlanServicePort {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    crate::factory::new(ryo_ryoql::factory::new(tokens, library, Off), Off)
}

fn sample_vocab() -> KindVocabulary {
    KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("alpha")),
        kinds: vec![
            KindWord::from(String::from("alpha-root")),
            KindWord::from(String::from("alpha-item")),
            KindWord::from(String::from("alpha-call")),
            KindWord::from(String::from("item-def")),
        ],
        fields: Vec::new(),
        fixed: Vec::new(),
    }
}

#[test]
fn expression_keys_only_compare_for_compatibility_with_other_keys() {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = vec![KindWord::from("root".to_owned())];
    let lower = |predicate: &str| {
        let text =
            format!("match x: root {{has y: root}} where x.expression_key {predicate}; emit x;");
        planner.lower(text.as_str().into(), &vocabulary, 1_usize.into())
    };
    for valid in ["= y.expression_key", "!= y.expression_key"] {
        let _plan = lower(valid).expect("compatible domains");
    }
    for invalid in [
        r#"= "abc""#,
        "!= y.text",
        "< y.expression_key",
        ">= y.expression_key",
    ] {
        assert!(
            matches!(lower(invalid), Err(PatternFault::Element)),
            "{invalid}"
        );
    }
}

#[test]
fn ancestor_rejects_sibling_descendant_searches_after_expansion() {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = vec![KindWord::from("node".to_owned())];
    let single = r#"pattern scope = "node" { contains "node" }; match x: "node" { ancestor @scope }; emit x;"#;
    let _plan = planner
        .lower(single.into(), &vocabulary, 1_usize.into())
        .expect("one descendant search is valid");
    let query = r#"pattern scope = "node" { contains "node" }; match x: "node" { ancestor @scope { contains "node" } }; emit x;"#;
    assert!(matches!(
        planner.lower(query.into(), &vocabulary, 1_usize.into()),
        Err(PatternFault::Element)
    ));
}

#[test]
fn resolves_fields_and_binds_scoped_counts() {
    let planner = patterns(Off, Off);
    check(&planner);
}
fn check(planner: &impl PatternPlanServicePort) {
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["root", "list", "item", "plus"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "items", "member"]
        .map(|word| FieldWord::from(word.to_owned()))
        .to_vec();
    let lower = |source| planner.lower(source, &vocabulary, 3_usize.into());
    let plan = lower("match x: root { items: list { count(member: item) > 7 } }; emit x;".into())
        .expect("bound plan");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    let edge = &plan.first.root.edges[0];
    assert_eq!(edge.navigation, Navigation::Field(1_u16.into()));
    assert_eq!(edge.target.edges[0].seal, Seal::MoreThan(7_usize.into()));
    assert!(matches!(
        lower("match x: root { bogus: item }; emit x;".into()),
        Err(PatternFault::Field(_))
    ));
    assert!(matches!(
        lower("match x: root; emit x suppress unknown(test);".into()),
        Err(PatternFault::Suppression(_))
    ));
    for bad in [
        "match x: absent; emit x;",
        "match x: root; emit y;",
        "pattern loop = @loop; match x: @loop; emit x;",
        "match x: token root; emit x;",
        "match x: root {not exists has y: item}; emit y;",
    ] {
        assert!(
            matches!(
                lower(bad.into()),
                Err(PatternFault::Kind(_)
                    | PatternFault::Definition(_)
                    | PatternFault::Binding(_)
                    | PatternFault::Element)
            ),
            "{bad}"
        );
    }
}

#[test]
fn regex_requires_a_lexical_binding_after_reference_expansion() {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["fn", "ident", "plus", "minus"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "op"]
        .map(|word| FieldWord::from(word.to_owned()))
        .to_vec();
    let lower = |source| planner.lower(source, &vocabulary, 1_usize.into());
    for source in [
        r#"match n: fn where n.matches = "foo"; emit n;"#,
        r#"match n: fn where n.capture = "(foo)"; emit n;"#,
        r#"pattern f = fn; match n: @f where n.excludes = "foo"; emit n;"#,
        r#"match n: fn where n.decoration_arguments matches "foo"; emit n;"#,
        "match n: fn { op: token plus } where n.op = minus; emit n;",
        r#"match n: fn where n.text matches "foo"; emit n;"#,
        r#"match n: fn { op: token plus } where n.text excludes "foo"; emit n;"#,
        r#"match n: fn where n.pattern_status matches "foo"; emit n;"#,
        r#"match n: fn where n.pattern_class matches "foo"; emit n;"#,
        "match n: fn where n.file matches 1; emit n;",
        "match n: fn where n.pattern_flags excludes 1; emit n;",
        "match n: fn where n.pattern_character matches 1; emit n;",
    ] {
        assert!(
            matches!(lower(source.into()), Err(PatternFault::Element)),
            "{source}"
        );
    }
    for source in [
        r#"match n: fn where n.text = "foo"; emit n;"#,
        r#"match n: token ident where n.capture = "(foo)"; emit n;"#,
        r#"match n: fn where n.string_decoded matches "foo"; emit n;"#,
        r#"match n: fn where n.file matches "^src/"; emit n;"#,
        r#"match n: fn where n.pattern_flags excludes "i"; emit n;"#,
        r#"match n: fn where n.pattern_character matches "[a-z]"; emit n;"#,
    ] {
        let _plan = lower(source.into()).expect("allowed text predicate");
    }
}

#[test]
fn specializes_an_imported_operator_after_refinement() {
    let mut library = PatternLibrary::default();
    let previous = library.0.insert(
        "arithmetic".to_owned().into(),
        "pattern sum = fn { op: token plus | minus };"
            .to_owned()
            .into(),
    );
    assert!(previous.is_none());
    let planner = patterns_with_library(Off, Off, library);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["fn", "ident", "plus", "minus"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "op"]
        .map(|word| FieldWord::from(word.to_owned()))
        .to_vec();
    let plan = planner
        .lower(
            "import pattern sum from arithmetic; match n: @sum where n.op = plus; emit n;".into(),
            &vocabulary,
            1_usize.into(),
        )
        .expect("refine");
    assert_eq!(plan.first.root.edges.len(), 0);
    assert_eq!(
        plan.first.root.tests,
        [super::types::StructuralTest::Tag(vec![2_u16.into()])]
    );
}

#[test]
fn path_predicates_require_declared_node_kinds() {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["root", "child", "leaf"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    let lower = |query: &str| {
        let source = format!("match x: root where x.flow_path = {query}; emit x;");
        planner.lower(source.as_str().into(), &vocabulary, 2_usize.into())
    };
    assert!(matches!(
        lower(r#"missing(root["["]/child)"#),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(r#"before(child,root/child,"[")"#),
        Err(PatternFault::Syntax(_))
    ));
    for query in [
        "missing(root/unknown)",
        "present(unknown/child)",
        "before(root|unknown,root/child)",
        "before(child,root/unknown)",
        "before(child,unknown/root)",
    ] {
        assert!(
            matches!(lower(query), Err(PatternFault::Kind(_))),
            "{query}"
        );
    }
    assert!(matches!(
        lower("repeated(root/leaf)"),
        Err(PatternFault::Element)
    ));
    assert_eq!(
        lower("missing(root/child)")
            .expect("declared chain")
            .first
            .conditions
            .len(),
        1
    );
    assert!(matches!(
        lower(r#""missing root/child""#),
        Err(PatternFault::Syntax(_))
    ));
}

#[test]
fn ancestor_products_are_checked_after_substitution() {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["root", "item"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    for query in [
        "pattern indirect = root { contains item, contains item }; match n: item { ancestor @indirect }; emit n;",
        "pattern indirect = root { contains item }; match n: item { ancestor @indirect { contains item } }; emit n;",
    ] {
        assert!(matches!(
            planner.lower(query.into(), &vocabulary, 2_usize.into()),
            Err(PatternFault::Element)
        ));
    }
}

#[test]
fn rejects_whole_file_and_cartesian_scans_in_lowered_ancestors() {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.roots = ["program", "source-file"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    vocabulary.kinds = ["leaf", "scope", "program", "source-file"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    let lower = |query: &str| planner.lower(query.into(), &vocabulary, 4_usize.into());
    for query in [
        "match x: leaf { ancestor program { contains leaf } }; emit x;",
        r#"match x: leaf { ancestor "source-file" { has scope { contains leaf } } }; emit x;"#,
        "pattern whole = program { contains leaf }; match x: leaf { ancestor @whole }; emit x;",
        "pattern whole = program; match x: leaf { ancestor @whole { contains leaf } }; emit x;",
        "match x: leaf { ancestor scope { contains leaf, contains scope } }; emit x;",
        "pattern pair = scope { contains leaf, has scope { contains leaf } }; match x: leaf { ancestor @pair }; emit x;",
        "match x: leaf { ancestor scope { contains scope { contains leaf } } }; emit x;",
        "match x: leaf; emit x; match x: leaf { ancestor _ { contains leaf } }; emit x;",
    ] {
        assert!(
            matches!(lower(query), Err(PatternFault::Element)),
            "{query}"
        );
    }
    for query in [
        "match x: leaf { ancestor program { has leaf } }; emit x;",
        "match x: leaf { ancestor scope { has scope { contains leaf } } }; emit x;",
        "match x: scope { contains scope, contains leaf }; emit x;",
    ] {
        let _plan = lower(query).expect(query);
    }
}

#[test]
fn ancestor_scans_depend_on_the_declared_file_root() {
    let planner = patterns(Off, Off);
    for (root, ancestor, accepted) in [("source-file", "module", true), ("module", "module", false)]
    {
        let mut vocabulary = sample_vocab();
        vocabulary.kinds = ["leaf", "source-file", "module"]
            .map(|name| KindWord::from(name.to_owned()))
            .to_vec();
        vocabulary.roots = vec![KindWord::from(root.to_owned())];
        for query in [
            format!("match x: leaf {{ ancestor {ancestor} {{ contains leaf }} }}; emit x;"),
            format!(
                "pattern scope = {ancestor} {{ contains leaf }}; match x: leaf {{ ancestor @scope }}; emit x;"
            ),
            format!(
                "pattern scope = {ancestor}; match x: leaf {{ ancestor @scope {{ contains leaf }} }}; emit x;"
            ),
        ] {
            let result = planner.lower(query.as_str().into(), &vocabulary, 3_usize.into());
            if accepted {
                let _plan = result.expect(&query);
            } else {
                assert!(
                    matches!(result, Err(PatternFault::Element)),
                    "{root} {query}"
                );
            }
        }
    }
}

#[test]
fn op_spelling_in_sets_and_token_only_regex_validate_against_vocabulary() -> Result<(), PatternFault>
{
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["leaf", "expr", "tok"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    vocabulary.fixed = ["&&", "||", "==", "!="]
        .map(|word| FixedName::from(word.to_owned()))
        .to_vec();
    vocabulary.grammar = vec![
        GrammarClosure {
            root: 0,
            children: vec![2],
            descendants: vec![2],
        },
        GrammarClosure {
            root: 1,
            children: vec![0, 1, 2],
            descendants: vec![0, 1, 2],
        },
    ];
    let lower = |query: &str| planner.lower(query.into(), &vocabulary, 2_usize.into());

    // Exact byte sets (`in` / `not in`) work on AST nodes; regexes remain strictly token-only.
    let _leaf_in = lower(r#"match x: leaf where x.text in ["bool", "char"]; emit x;"#)?;
    let _leaf_not_in = lower(r#"match x: leaf where x.text not in ["_"]; emit x;"#)?;
    let _tok_re = lower(r#"match x: token tok where x.excludes = "^_"; emit x;"#)?;
    assert!(matches!(
        lower(r#"match x: leaf where x.excludes = "^_"; emit x;"#),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(r#"match x: expr where x.matches = "foo"; emit x;"#),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(r#"match x: _ where x.excludes = "foo"; emit x;"#),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower("match x: _; emit x;"),
        Err(PatternFault::Element)
    ));
    let _field_wild = lower("match x: expr { has _ }; emit x;")?;

    // Operator spelling validates strictly against vocabulary.fixed.
    let _op_eq = lower(r#"match x: expr where x.op = "&&"; emit x;"#)?;
    let _op_in = lower(r#"match x: expr where x.op in ["&&", "||"]; emit x;"#)?;
    let _op_not_in = lower(r#"match x: expr where x.op not in ["==", "!="]; emit x;"#)?;
    assert!(matches!(
        lower(r#"match x: expr where x.op = "bogus"; emit x;"#),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(r#"match x: expr where x.op in ["&&", "bogus"]; emit x;"#),
        Err(PatternFault::Element)
    ));

    // Clause-level `in` / `not in` validates scalar domain.
    let _where_in =
        lower(r#"match x: leaf where x.binding_kind not in ["const", "parameter"]; emit x;"#)?;
    Ok(())
}

#[test]
fn keyed_after_inference_and_sibling_cartesian_rails_enforce_at_compile_time()
-> Result<(), PatternFault> {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["item", "leaf", "box"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    let lower = |query: &str| planner.lower(query.into(), &vocabulary, 3_usize.into());

    // Existential `after` with an indexable `where` equality automatically infers `EdgeKey::Equal`.
    let plan = lower(
        "match item { has b: leaf, after item { has n: leaf } } where n.static_name = b.static_name; emit n;",
    )?;
    assert!(matches!(
        plan.first.root.edges[1].key,
        super::types::EdgeKey::Equal { .. }
    ));

    // Non-existential `first after` or `first has ... { after ... }` does NOT push `where` equality into `EdgeKey`.
    let first_plan = lower(
        "match item { has b: leaf, first after item { has n: leaf } } where n.static_name = b.static_name; emit n;",
    )?;
    assert_eq!(
        first_plan.first.root.edges[1].key,
        super::types::EdgeKey::Unkeyed
    );
    let nested_first_plan =
        lower("match item { first has a: leaf { after b: leaf } } where a.text = b.text; emit a;")?;
    assert_eq!(
        nested_first_plan.first.root.edges[0].target.edges[0].key,
        super::types::EdgeKey::Unkeyed
    );

    // Unindexable properties (`line`, `decoration_item`) do NOT infer a key; `numeric_order` now indexes cleanly.
    assert!(matches!(
        lower(
            "match item { has b: leaf, after item { has n: leaf, contains box } } where n.line = b.line; emit n;"
        ),
        Err(PatternFault::Element)
    ));
    let deco_plan = lower(
        "match item { has b: leaf, after item { has n: leaf } } where n.decoration_item = b.decoration_item; emit n;",
    )?;
    assert_eq!(
        deco_plan.first.root.edges[1].key,
        super::types::EdgeKey::Unkeyed
    );
    let float_plan = lower(
        "match item { has b: leaf, after item { has n: leaf } } where n.numeric_order = b.numeric_order; emit n;",
    )?;
    assert_eq!(
        float_plan.first.root.edges[1].key,
        super::types::EdgeKey::Equal {
            sibling: ryo_table::table::types::Count(0),
            owner: ryo_table::table::types::Count(1),
            property: super::types::MatchProperty::Fact(
                ryo_relations::description::types::SyntaxProperty::NumericOrder
            ),
        }
    );
    // Repeated same-child sibling edges infer an O(N) hash-bucketed `EdgeKey::Equal`.
    let repeated_field_plan = lower(
        "match item { has a: leaf, has b: leaf } where a.start < b.start and a.static_name = b.static_name; emit b;",
    )?;
    assert_eq!(
        repeated_field_plan.first.root.edges[1].key,
        super::types::EdgeKey::Equal {
            sibling: ryo_table::table::types::Count(0),
            owner: ryo_table::table::types::Count(1),
            property: super::types::MatchProperty::Fact(
                ryo_relations::description::types::SyntaxProperty::StaticName
            ),
        }
    );

    // Cyclic sibling equalities (`after` and `before` keying off each other) never infer a cyclic key.
    assert!(matches!(
        lower(
            "match item { after a: leaf, before b: leaf } where a.static_name = b.static_name; emit a;"
        ),
        Err(PatternFault::Element)
    ));
    Ok(())
}

#[test]
fn sibling_cartesian_rails_and_op_spelling_enforce_at_compile_time() -> Result<(), PatternFault> {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["item", "leaf", "box"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    let lower = |query: &str| planner.lower(query.into(), &vocabulary, 3_usize.into());

    // Compile-time perf rails: forbid nested/paired multi-row siblings, ancestor+sibling, and after + contains.
    assert!(matches!(
        lower("match n: item { after item { after item } }; emit n;"),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower("match n: item { after item, after box }; emit n;"),
        Err(PatternFault::Element)
    ));
    // Single-witness `last after` + `first before` with at most 1 row each is linear, so allowed.
    let _linear_bounded = lower("match n: item { last after item, first before box }; emit n;")?;
    // Bounded `first after` + `first before` with inner multi-row captures can still form M x N Cartesian rows -> rejected.
    assert!(matches!(
        lower(
            "match item { first after item { has a: leaf }, first before item { has b: leaf } } where a.start < b.start; emit a;"
        ),
        Err(PatternFault::Element)
    ));
    // Bounded `first after` + `first before` with regex captures can emit multiple capture rows per witness -> rejected.
    // Use `tok` (index 3, >= node_count 3) as a real token kind and verify single-capture control succeeds.
    let mut tok_vocab = vocabulary.clone();
    tok_vocab.kinds.push(KindWord::from("tok".to_owned()));
    tok_vocab.fixed = ["==", "!="]
        .map(|word| FixedName::from(word.to_owned()))
        .to_vec();
    let lower_tok = |query: &str| planner.lower(query.into(), &tok_vocab, 3_usize.into());
    let _single_capture = lower_tok(
        "match item { first after a: token tok where a.capture = \"(x)\" }; emit a;",
    )?;
    assert!(matches!(
        lower_tok(
            "match item { first after a: token tok where a.capture = \"(x)\", first before b: token tok where b.capture = \"(y)\" } where a.start < b.start; emit a;"
        ),
        Err(PatternFault::Element)
    ));
    // Verify `op`, `op in [...]` (both kind tags and spelling filters), and empty `op in []` rejection.
    let op_tag = lower_tok(r#"match n: item where n.op in ["tok"]; emit n;"#)?;
    assert!(matches!(op_tag.first.root.tests.first(), Some(super::types::StructuralTest::Tag(_))));
    let op_spell = lower_tok(r#"match n: item where n.op in ["==", "!="]; emit n;"#)?;
    assert!(matches!(op_spell.first.root.tests.first(), Some(super::types::StructuralTest::OpSpelling(_))));
    let op_eq = lower_tok("match n: item { has a: box, has b: box } where a.op = b.op; emit n;")?;
    assert_eq!(op_eq.first.conditions.len(), 1);
    assert!(matches!(
        lower_tok("match n: item where n.op in []; emit n;"),
        Err(PatternFault::Syntax(_))
    ));
    assert!(matches!(
        lower("match n: item { ancestor box { after item } }; emit n;"),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower("match n: item { after item { contains leaf } }; emit n;"),
        Err(PatternFault::Element)
    ));
    // Even keyed `after` forbids nested `contains` until the O(N) hash-indexed sibling executor lands.
    assert!(matches!(
        lower(
            "match item { has b: leaf, after item { has n: leaf, contains box } } where n.static_name = b.static_name; emit n;"
        ),
        Err(PatternFault::Element)
    ));
    Ok(())
}

#[test]
fn qualified_name_and_where_or_enforce_rails() -> Result<(), PatternFault> {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["call", "name", "expr"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    let lower = |query: &str| planner.lower(query.into(), &vocabulary, 3_usize.into());

    // QualifiedName with `in [...]` for import-resolved call matching.
    let qn = lower(
        r#"match n: call { has f: name } where f.qualified_name in ["pkg.alpha", "pkg.beta"]; emit n;"#,
    )?;
    assert_eq!(qn.first.conditions.len(), 1);

    // Parenthesized `or` in `where` with nested `and` branch.
    let disj = lower(
        "match n: call { has a: name, has b: name } where (a.start != b.start or (a.start = b.start and a.end < b.end)) and a.qualified_name = b.qualified_name; emit n;",
    )?;
    assert_eq!(disj.first.conditions.len(), 1);
    assert_eq!(disj.first.or_groups.len(), 1);
    assert_eq!(disj.first.or_groups[0].0.len(), 2);

    // Reject window aggregates, flow paths, and multi-item collections inside `where (... or ...)`.
    assert!(matches!(
        lower(
            "match n: call { has a: name } where (max(a.start) = a.start or a.start = 1); emit n;"
        ),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(
            r#"match n: call { has a: name } where (a.binding_target = "x" or a.start = 1); emit n;"#
        ),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(
            r#"match n: call { has a: name } where (a.binding_declaration = "x" or a.start = 1); emit n;"#
        ),
        Err(PatternFault::Element)
    ));

    // Required `explain` contract reports exact static RyoQL construct counts.
    let profile = planner.explain(&disj);
    assert_eq!(profile.clauses, 1_usize.into());
    assert_eq!(profile.or_groups, 1_usize.into());
    assert_eq!(profile.semantic_conditions, 1_usize.into());
    assert_eq!(profile.unkeyed_sibling_edges, 0_usize.into());
    assert_eq!(profile.token_root_clauses, 0_usize.into());

    // Explicit `by <prop>` on `after`/`before` lowers directly to `EdgeKey::Equal`.
    let keyed = lower("match p2: call { last after p1: call by text }; emit p2;")?;
    assert!(matches!(
        keyed.first.root.edges[0].key,
        super::types::EdgeKey::Equal {
            property: super::types::MatchProperty::Text,
            ..
        }
    ));
    // Anonymous target in `not exists after ... by static_name` gets a synthetic key slot cleanly.
    let keyed_absent = lower("match p2: call { not exists after call by static_name }; emit p2;")?;
    assert!(matches!(
        keyed_absent.first.root.edges[0].key,
        super::types::EdgeKey::Equal {
            property: super::types::MatchProperty::Fact(
                ryo_relations::description::types::SyntaxProperty::StaticName,
            ),
            ..
        }
    ));
    // Non-indexable key property is rejected during lowering.
    assert!(matches!(
        lower("match p2: call { last after p1: call by line }; emit p2;"),
        Err(PatternFault::Element)
    ));
    Ok(())
}

#[test]
fn lowers_const_aliases_disjunctive_patterns_and_contains_self() -> Result<(), PatternFault> {
    let mut library = PatternLibrary::default();
    assert!(
        library
            .0
            .insert(
                "pkg/shared".to_owned().into(),
                r#"const IMMUTABLE = ["int", "str"];"#.to_owned().into(),
            )
            .is_none()
    );
    let planner = patterns_with_library(Off, Off, library);
    let mut vocabulary = sample_vocab();
    vocabulary.roots = vec![KindWord::from("program".to_owned())];
    vocabulary.kinds = ["program", "func", "block", "return", "call", "scope", "tok"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "body", "arg", "callee"]
        .map(|name| FieldWord::from(name.to_owned()))
        .to_vec();
    vocabulary.fixed = ["+", "|"]
        .map(|word| FixedName::from(word.to_owned()))
        .to_vec();
    let lower = |query: &str| planner.lower(query.into(), &vocabulary, 6_usize.into());

    // Lift 1: local + imported `const` aliases resolve into ByteSet / OpSpelling / SourceOneOf.
    let const_plan = lower(
        r#"
        const OPS = ["+"];
        import const IMMUTABLE from "pkg/shared";
        match c: call { arg: a: block where a.text in @IMMUTABLE } where c.op in @OPS and c.qualified_name not in @IMMUTABLE and c.file glob @IMMUTABLE;
        emit c;
        "#,
    )?;
    assert_eq!(const_plan.first.conditions.len(), 2);
    assert!(matches!(
        lower("match c: call where c.qualified_name in @MISSING; emit c;"),
        Err(PatternFault::Definition(_))
    ));
    assert!(matches!(
        lower(r#"const DUP = ["a"]; pattern DUP = call; match c: call; emit c;"#),
        Err(PatternFault::Duplicate(_))
    ));

    // Lift 2: disjunctive pattern bodies and inline `{ ... } | { ... }` with capture, regex, and Cartesian rails.
    let disj = lower(
        "pattern sink = call { arg: x: block } | func { body: x: block }; match @sink; emit x;",
    )?;
    assert_eq!(disj.alternatives.len(), 1);
    let inline_alt = lower("match c: call { arg: x: block } | { callee: x: block }; emit x;")?;
    assert_eq!(inline_alt.alternatives.len(), 1);
    let demorgan = lower(
        "pattern sink = call { arg: block } | return; match f: func { not exists body: @sink }; emit f;",
    )?;
    assert_eq!(demorgan.alternatives.len(), 0);
    assert_eq!(demorgan.first.root.edges.len(), 2);
    for (bad, expect_element) in [
        ("pattern bad = call { arg: x: block } | func { body: block }; match @bad; emit x;", false),
        (r#"pattern mixed = token tok | call; match x: @mixed where x.text matches "a"; emit x;"#, true),
        ("pattern scan = func { body: block } | func { contains call }; match x: call { ancestor program { has @scan } }; emit x;", true),
        ("match x: return { ancestor program { body: contains_self return } }; emit x;", true),
        ("match f: func { first body: contains_self return }; emit f;", true),
    ] {
        let fault = lower(bad).expect_err(bad);
        assert_eq!(
            matches!(fault, PatternFault::Element),
            expect_element,
            "{bad}: {fault:?}"
        );
    }

    // Lift 3: `contains_self` (field-rooted + standalone + De Morgan).
    let field_self = lower("match f: func { body: contains_self outside(scope) r: return }; emit r;")?;
    assert_eq!(field_self.alternatives.len(), 1);
    assert!(!field_self.alternatives[0].root.edges[0].target.kinds.contains(&5_u16.into()));
    let absent_self = lower("match f: func { not exists body: contains_self outside(scope) return }; emit f;")?;
    assert_eq!(absent_self.alternatives.len(), 0);
    assert_eq!(absent_self.first.root.edges.len(), 2);
    let standalone = lower("match e: block | return { contains_self r: return } where e.start = r.start; emit r;")?;
    assert_eq!(standalone.alternatives.len(), 1);
    Ok(())
}

#[test]
fn lowers_multi_branch_steps_and_inline_not_exists_regex() -> Result<(), PatternFault> {
    let planner = patterns(Off, Off);
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["decl", "pointer-type", "generic-type", "binary-expr", "prop", "tok"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "type", "left"]
        .map(|name| FieldWord::from(name.to_owned()))
        .to_vec();
    vocabulary.fixed = ["|"]
        .map(|word| FixedName::from(word.to_owned()))
        .to_vec();
    let lower = |query: &str| planner.lower(query.into(), &vocabulary, 5_usize.into());

    // Lift 4: single named step preserves `EdgePath::Through`; multi/unfielded/predicated lowers to `ThroughAny`.
    let single = lower(r#"step g = "generic-type".type; match d: decl { type: through(g)* p: prop }; emit p;"#)?;
    assert!(matches!(single.first.root.edges[0].through, super::types::EdgePath::Through(_)));
    let multi = lower(
        r#"
        const UNION_OPS = ["|"];
        step peel = "pointer-type"._ | "generic-type".type | b: "binary-expr".left where b.op in @UNION_OPS;
        match d: decl { type: through(peel)* p: prop };
        emit p;
        "#,
    )?;
    assert!(matches!(
        &multi.first.root.edges[0].through,
        super::types::EdgePath::ThroughAny(branches)
            if branches.len() == 3 && branches[0].field == super::types::WrapperField::Any && branches[2].tests.len() == 1
    ));
    assert!(matches!(
        lower("step bad = tok._; match d: decl { type: through(bad)* p: prop }; emit p;"),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(r#"step bad = w: "binary-expr".left where w.text matches "x"; match d: decl { type: through(bad)* p: prop }; emit p;"#),
        Err(PatternFault::Element)
    ));

    // Lift 5: inline `matches`/`excludes` inside `not exists` on bounded facts and tokens, rejecting Node text / closed enums.
    let inline_re = lower(
        r#"
        match d: decl {
            not exists has p: prop where p.static_name matches "^4[0-9]{2}$" and p.static_name excludes "^49",
            not exists has t: token tok where t.text matches "^_"
        };
        emit d;
        "#,
    )?;
    assert_eq!(inline_re.first.root.edges[0].target.tests.len(), 2);
    assert_eq!(inline_re.first.root.edges[1].target.tests.len(), 1);
    assert_eq!(usize::from(planner.explain(&inline_re).regex_predicates), 3);
    assert!(matches!(
        lower(r#"match d: decl { not exists has p: prop where p.text matches "^4" }; emit d;"#),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(r#"match d: decl { not exists has p: prop where p.pattern_status matches "ok" }; emit d;"#),
        Err(PatternFault::Element)
    ));
    Ok(())
}

fn wave_c_vocab() -> KindVocabulary {
    let mut vocabulary = sample_vocab();
    vocabulary.kinds = ["code-block", "table", "elem", "attr", "word"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    vocabulary
}

#[test]
fn wave_c_line_spatial_and_prev_next_contracts() -> Result<(), PatternFault> {
    let planner = patterns(Off, Off);
    let vocabulary = wave_c_vocab();
    let lower = |query: &str| planner.lower(query.into(), &vocabulary, 4_usize.into());

    let line_out = lower(
        r#"match l: line outside("code-block") { prev p: line where p.text = "" } where l.text matches " +$"; emit l;"#,
    )?;
    assert!(matches!(
        &line_out.first.root.line_spatial,
        super::types::LineSpatialFilter::Outside(kinds) if kinds.len() == 1
    ));
    assert_eq!(line_out.first.root.edges[0].navigation, Navigation::Prev);
    assert_eq!(
        line_out.first.root.edges[0].target.element,
        super::types::MatchElement::Line
    );
    let line_in = lower(r#"match l: line inside("table") { next n: line }; emit l;"#)?;
    assert!(matches!(
        &line_in.first.root.line_spatial,
        super::types::LineSpatialFilter::Inside(kinds) if kinds.len() == 1
    ));
    assert!(matches!(
        lower(r#"match l: line outside("missing"); emit l;"#),
        Err(PatternFault::Kind(_))
    ));
    for bad in [
        r#"match e: elem outside("table"); emit e;"#,
        "match l: line { has x: elem }; emit l;",
        "match l: line { prev x: elem }; emit l;",
        "match e: elem { prev l: line }; emit e;",
    ] {
        assert!(matches!(lower(bad), Err(PatternFault::Element)), "{bad}");
    }
    Ok(())
}

#[test]
fn wave_c_tuples_gaps_distinct_and_depth_metrics() -> Result<(), PatternFault> {
    let planner = patterns(Off, Off);
    let vocabulary = wave_c_vocab();
    let lower = |query: &str| planner.lower(query.into(), &vocabulary, 4_usize.into());

    let plan = lower(
        r#"
        const PAIRS = [("img", "align"), ("td", "width")];
        const WORDS = ["a", "b"];
        match e: elem { has a: attr }
        where (lower(e.static_name), a.static_name) in @PAIRS
          and leading_gap(a) matches "\n"
          and len(trailing_gap(e)) >= 0
          and distinct_matches(a.string_decoded, "\\S+") < count_matches(a.string_decoded, "\\S+")
          and prior_count_in_file((e.start, a.static_name)) = 0
          and count_in_file((e.start, a.static_name)) >= 1
          and first_in_file((e.start, a.static_name)) = (e.start, a.static_name)
          and ancestor_count(e, "table", "code-block") = 0
          and child_count(e, "attr") > 0;
        emit e;
        "#,
    )?;
    assert_eq!(plan.first.conditions.len(), 9);
    for bad in [
        r#"const PAIRS = [("a", "b")]; match e: elem { has a: attr } where (e.text, a.text, "c") in @PAIRS; emit e;"#,
        r#"const WORDS = ["a", "b"]; match e: elem { has a: attr } where (e.text, a.text) in @WORDS; emit e;"#,
        r#"const PAIRS = [("a", "b")]; match e: elem where e.text in @PAIRS; emit e;"#,
        r#"const PAIRS = [("a", "b")]; match e: elem where (e.start, e.text) in @PAIRS; emit e;"#,
        r#"match e: elem where distinct_matches(e.text, "\\S+") > 0; emit e;"#,
        r#"match e: elem where child_count(e, "word") > 0; emit e;"#,
    ] {
        assert!(matches!(lower(bad), Err(PatternFault::Element)), "{bad}");
    }
    assert!(matches!(
        lower(r#"match e: elem where ancestor_count(e, "nope") > 0; emit e;"#),
        Err(PatternFault::Kind(_))
    ));
    assert!(matches!(
        lower(r#"match e: elem where child_count(e, "nope") > 0; emit e;"#),
        Err(PatternFault::Kind(_))
    ));
    Ok(())
}
