//! Structural admission is closed over both provider vocabularies.
use super::interface::PatternPlanServicePort;
use super::types::{CaptureMode, Navigation, PatternFault, Seal};
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldWord,
    FixedName, GrammarClosure, KindVocabulary, KindWord, LanguageName, MultiValuedFields,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxPropertyMask,
};
use ryo_ryoql::pattern::types::PatternLibrary;

mod lifecycle_depth;
mod lifts;

fn patterns(_: Off, _: Off) -> impl PatternPlanServicePort {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let lowerer = crate::pattern_lower::factory::new(
        super::concepts::pattern_lowerer::factory::new(Off),
        Off,
    );
    crate::factory::new(
        ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off),
        lowerer,
        Off,
    )
}

fn patterns_with_library(_: Off, _: Off, library: PatternLibrary) -> impl PatternPlanServicePort {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let lowerer = crate::pattern_lower::factory::new(
        super::concepts::pattern_lowerer::factory::new(Off),
        Off,
    );
    crate::factory::new(ryo_ryoql::factory::new(tokens, library, Off), lowerer, Off)
}

fn sample_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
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
        planner.lower_with_capabilities(
            text.as_str().into(),
            &vocabulary,
            1_usize.into(),
            sample_caps(),
        )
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
        .lower_with_capabilities(single.into(), &vocabulary, 1_usize.into(), sample_caps())
        .expect("one descendant search is valid");
    let query = r#"pattern scope = "node" { contains "node" }; match x: "node" { ancestor @scope { contains "node" } }; emit x;"#;
    assert!(matches!(
        planner.lower_with_capabilities(query.into(), &vocabulary, 1_usize.into(), sample_caps()),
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
    let lower = |source| {
        planner.lower_with_capabilities(source, &vocabulary, 3_usize.into(), sample_caps())
    };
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
    let lower = |source| {
        planner.lower_with_capabilities(source, &vocabulary, 1_usize.into(), sample_caps())
    };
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
    let mut library = PatternLibrary::empty();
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
        .lower_with_capabilities(
            "import pattern sum from arithmetic; match n: @sum where n.op = plus; emit n;".into(),
            &vocabulary,
            1_usize.into(),
            sample_caps(),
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
        planner.lower_with_capabilities(
            source.as_str().into(),
            &vocabulary,
            2_usize.into(),
            sample_caps(),
        )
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
            planner.lower_with_capabilities(
                query.into(),
                &vocabulary,
                2_usize.into(),
                sample_caps()
            ),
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
    let lower = |query: &str| {
        planner.lower_with_capabilities(query.into(), &vocabulary, 4_usize.into(), sample_caps())
    };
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
            let result = planner.lower_with_capabilities(
                query.as_str().into(),
                &vocabulary,
                3_usize.into(),
                sample_caps(),
            );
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
    let lower = |query: &str| {
        planner.lower_with_capabilities(query.into(), &vocabulary, 2_usize.into(), sample_caps())
    };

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
    let lower = |query: &str| {
        planner.lower_with_capabilities(query.into(), &vocabulary, 3_usize.into(), sample_caps())
    };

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
    // Unindexable `decoration_item` does NOT infer an `EdgeKey::Equal` on a linear `after` edge.
    let deco_plan = lower(
        "match b: item { after n: item } where n.decoration_item = b.decoration_item; emit n;",
    )?;
    assert_eq!(
        deco_plan.first.root.edges[0].key,
        super::types::EdgeKey::Unkeyed
    );
    // Unkeyed `has b` paired with unkeyed `after { has n }` is rejected as a Cartesian product.
    assert!(matches!(
        lower(
            "match item { has b: leaf, after item { has n: leaf } } where n.decoration_item = b.decoration_item; emit n;"
        ),
        Err(PatternFault::Element)
    ));
    // Two independent unkeyed capture-exporting `has` edges are rejected as a Cartesian product.
    assert!(matches!(
        lower("match item { has a: leaf, has b: leaf } where a.start < b.start; emit b;"),
        Err(PatternFault::Element)
    ));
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
    let lower = |query: &str| {
        planner.lower_with_capabilities(query.into(), &vocabulary, 3_usize.into(), sample_caps())
    };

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
    let lower_tok = |query: &str| {
        planner.lower_with_capabilities(query.into(), &tok_vocab, 3_usize.into(), sample_caps())
    };
    let _single_capture =
        lower_tok("match item { first after a: token tok where a.capture = \"(x)\" }; emit a;")?;
    assert!(matches!(
        lower_tok(
            "match item { first after a: token tok where a.capture = \"(x)\", first before b: token tok where b.capture = \"(y)\" } where a.start < b.start; emit a;"
        ),
        Err(PatternFault::Element)
    ));
    // Verify `op`, `op in [...]` (both kind tags and spelling filters), and empty `op in []` rejection.
    let op_tag = lower_tok(r#"match n: item where n.op in ["tok"]; emit n;"#)?;
    assert!(matches!(
        op_tag.first.root.tests.first(),
        Some(super::types::StructuralTest::Tag(_))
    ));
    let op_spell = lower_tok(r#"match n: item where n.op in ["==", "!="]; emit n;"#)?;
    assert!(matches!(
        op_spell.first.root.tests.first(),
        Some(super::types::StructuralTest::OpSpelling(_))
    ));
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
    let lower = |query: &str| {
        planner.lower_with_capabilities(query.into(), &vocabulary, 3_usize.into(), sample_caps())
    };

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

    // Wildcard token on `op` field preserves the field presence edge (never dropped).
    let mut op_vocab = vocabulary.clone();
    op_vocab.fields.push(FieldWord::from("op".to_owned()));
    op_vocab.kinds.push(KindWord::from("plus".to_owned()));
    let wildcard_op = planner.lower_with_capabilities(
        "match n: call { op: token _ }; emit n;".into(),
        &op_vocab,
        3_usize.into(),
        sample_caps(),
    )?;
    assert_eq!(
        wildcard_op.first.root.edges.len(),
        1,
        "local wildcard op token-field edge must be preserved for presence checking"
    );
    let concrete_op = planner.lower_with_capabilities(
        "match n: call { op: token plus }; emit n;".into(),
        &op_vocab,
        3_usize.into(),
        sample_caps(),
    )?;
    assert_eq!(concrete_op.first.root.edges.len(), 0);
    assert_eq!(concrete_op.first.root.tests.len(), 1);
    Ok(())
}
