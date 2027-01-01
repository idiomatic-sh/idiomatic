//! Exact Rust `ryo::query::select` <-> Starlark `Query` equivalence proofs for `VmStarlarkRustAdapter`.

use instrumentation::Off;
use ryo::query::RuleId;
use ryo::query::select::{
    Branch, CountBound, CountPred, CountSelector, CrossSelector, Expr, Kinds, MatchKey, NodeVar,
    PropRef, Property, Query, Selector, SpanPoint, SyntaxProperty, ValueMod,
};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort as _;
use ryo_bindings::binding::types::{
    ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source,
};
use std::collections::BTreeMap;

fn var(ord: usize) -> NodeVar {
    NodeVar::scoped(0_usize.into(), ord.into())
}

fn eval_star(source: &str) -> Query {
    eval_star_with_params(source, BTreeMap::new()).expect("starlark query builds")
}

fn eval_star_with_params(
    source: &str,
    params: BTreeMap<ParamKey, ParamValue>,
) -> Result<Query, BindingError> {
    let service = crate::factory::new(Off);
    let rules = service.load(Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("equiv/rule"),
            path: ScriptFile::from("rules/equiv.star"),
            source: Source::from(source),
            params,
        }],
        libraries: BTreeMap::new(),
    })?;
    Ok(rules.0.into_iter().next().expect("one rule").query)
}

#[test]
fn equiv_single_file_ast_nav_has_no_count_emit_span_cond_suppress() {
    let star_query = eval_star(
        r#"
root = select.ast("pair", scope_id = not_(0))
dup = root.after_same("static_name", "pair")
lhs = field("left")
rhs = field("right", text = lhs.text)
QUERY = query(
    dup.has(
        lhs,
        rhs,
        char_len(lhs.text).is_(gt(2)),
    )
    .no(child("comment"))
    .count(child("argument"), gt(1))
    .emit(dup)
    .span(lhs.line_start, rhs.next_line),
    suppress = suppress_scoped("allow_dup", scope = root),
)
"#,
    );

    let (v1, v2, v3, v4, v5, v6) = (var(1), var(2), var(3), var(4), var(5), var(6));
    let rust_sel = Selector::ast("pair")
        .bind(v1)
        .fact_num(SyntaxProperty::ScopeId, ValueMod::not_(0_i64))
        .after_matching(v1, v2, Property::Fact(SyntaxProperty::StaticName), "pair")
        .bind(v2)
        .prop_is(
            Property::Fact(SyntaxProperty::StaticName),
            PropRef::fact(v1, SyntaxProperty::StaticName),
        )
        .has(Branch::field("left", Selector::any().bind(v3)))
        .has(Branch::field(
            "right",
            Selector::any()
                .bind(v4)
                .prop_is(Property::Text, PropRef::text(v3)),
        ))
        .check(Expr::text_of(v3).char_len().gt(Expr::num(2_i64)))
        .no(Branch::child(Selector::ast("comment").bind(v5)))
        .count(
            Branch::child(Selector::ast("argument").bind(v6)),
            CountBound::more_than(1_usize),
        )
        .emit(v2)
        .emit_range(v2, SpanPoint::LineStart(v3), SpanPoint::NextLine(v4));
    let rust_query = Query::of(rust_sel).suppress_scoped_on("allow_dup", v1);
    assert_eq!(star_query, rust_query);
}

#[test]
fn equiv_language_funnel_glob_contents_line_ast() {
    let star_glob_ast = eval_star(
        r#"
QUERY = query(
    select.lang("rust").glob("src/**/*.rs").ast("call-expression", text = "panic")
)
"#,
    );
    let rust_glob_ast = Query::of(
        Selector::lang("rust")
            .glob("src/**/*.rs")
            .ast("call-expression")
            .bind(var(2))
            .text("panic"),
    );
    assert_eq!(star_glob_ast, rust_glob_ast);

    let star_contents = eval_star(
        r#"
QUERY = query(select.lang("rust").contents(matches = r"unsafe"))
"#,
    );
    let rust_contents = Query::of(
        Selector::lang("rust")
            .contents()
            .bind(var(1))
            .matches("unsafe"),
    );
    assert_eq!(star_contents, rust_contents);

    let star_line = eval_star(
        r#"
QUERY = query(select.lang("rust").line(outside = "string", matches = r"TODO"))
"#,
    );
    let rust_line = Query::of(
        Selector::lang("rust")
            .line_outside(["string"])
            .bind(var(1))
            .matches("TODO"),
    );
    assert_eq!(star_line, rust_line);

    let star_ast = eval_star(
        r#"
QUERY = query(select.lang("rust").ast("identifier", text = "foo"))
"#,
    );
    let rust_ast = Query::of(
        Selector::lang("rust")
            .ast("identifier")
            .bind(var(1))
            .text("foo"),
    );
    assert_eq!(star_ast, rust_ast);
}

#[test]
fn equiv_line_contents_dir_companions_and_single_file_with_fields() {
    let (v1, v2, v3) = (var(1), var(2), var(3));

    let star_line = eval_star(
        r#"
ln = select.line(outside = "string", matches = r"TODO")
QUERY = query(
    ln.prev(text = not_(""))
        .no(next(matches = r"^$"))
        .with_fields(raw = ln.text)
)
"#,
    );
    let rust_line = Query::of(
        Selector::line_outside(["string"])
            .bind(v1)
            .matches("TODO")
            .prev(Kinds::wildcard())
            .bind(v2)
            .text(ValueMod::not_(""))
            .no(Branch::next(Selector::any().bind(v3).matches("^$")))
            .with_field("raw", PropRef::text(v1)),
    );
    assert_eq!(star_line, rust_line);

    let star_contents = eval_star(
        r##"
f = select.contents(starts_with = not_("#!"), ends_with = "\n", capture = r"(KEY=\w+)")
QUERY = query(f.with_fields(path = f.file))
"##,
    );
    let rust_contents = Query::of(
        Selector::contents()
            .bind(v1)
            .starts_with(ValueMod::not_("#!"))
            .ends_with("\n")
            .capture(r"(KEY=\w+)")
            .with_field("path", PropRef::of(v1, Property::File)),
    );
    assert_eq!(star_contents, rust_contents);

    let star_dir = eval_star(
        r#"
QUERY = query(select.glob("**/rules/*/").has("query.star").no("cases.toml"))
"#,
    );
    let rust_dir = Query::of(
        Selector::glob("**/rules/*/")
            .has_file("query.star")
            .no_file("cases.toml"),
    );
    assert_eq!(star_dir, rust_dir);
}

#[test]
fn equiv_cross_file_has_and_no_with_on() {
    let (v1, v2) = (var(1), var(2));

    let star_has = eval_star(
        r#"
defs = select.ast("export-decl")
uses = select.ast("import-spec")
QUERY = query(defs.has(uses, on = (defs.static_name, uses.static_name)).with_fields(sym = defs.static_name))
"#,
    );
    let rust_has = Query::of(
        CrossSelector::matching(
            Selector::ast("export-decl").bind(v1),
            Selector::ast("import-spec").bind(v2),
            MatchKey::pair(
                PropRef::fact(v1, SyntaxProperty::StaticName),
                PropRef::fact(v2, SyntaxProperty::StaticName),
            ),
        )
        .with_field("sym", PropRef::fact(v1, SyntaxProperty::StaticName)),
    );
    assert_eq!(star_has, rust_has);

    let star_no = eval_star(
        r#"
defs = select.ast("export-decl")
uses = select.ast("import-spec")
QUERY = query(defs.no(uses, on = "static_name"))
"#,
    );
    let rust_no = Query::of(CrossSelector::without(
        Selector::ast("export-decl").bind(v1),
        Selector::ast("import-spec").bind(v2),
        MatchKey::pair(
            PropRef::fact(v1, SyntaxProperty::StaticName),
            PropRef::fact(v2, SyntaxProperty::StaticName),
        ),
    ));
    assert_eq!(star_no, rust_no);
}

#[test]
fn equiv_cross_file_count_by_with_distinct() {
    let v1 = var(1);
    let star_count = eval_star(
        r#"
decls = select.ast("type-decl")
QUERY = query(decls.count(gt(1), by = "static_name", distinct = "file"))
"#,
    );
    let rust_count = Query::of(
        CountSelector::count_by(
            Selector::ast("type-decl").bind(v1),
            PropRef::fact(v1, SyntaxProperty::StaticName),
            CountPred::gt(1_usize),
        )
        .distinct(PropRef::of(v1, Property::File)),
    );
    assert_eq!(star_count, rust_count);
}

#[test]
fn equiv_graph_cycles_and_reachable_count() {
    let v1 = var(1);

    let star_cycles = eval_star(
        r#"
imp = select.ast("import-decl")
QUERY = query(imp.cycles(from_ = imp.module, to = imp.string_decoded))
"#,
    );
    let rust_cycles = Query::of(CrossSelector::cycles(
        Selector::ast("import-decl").bind(v1),
        PropRef::of(v1, Property::FileModule),
        PropRef::fact(v1, SyntaxProperty::StringDecoded),
    ));
    assert_eq!(star_cycles, rust_cycles);

    let star_reachable = eval_star(
        r#"
imp = select.ast("import-decl")
QUERY = query(imp.reachable(from_ = imp.module, to = imp.string_decoded).count(gt(2)))
"#,
    );
    let rust_reachable = Query::of(CrossSelector::reachable_count(
        Selector::ast("import-decl").bind(v1),
        PropRef::of(v1, Property::FileModule),
        PropRef::fact(v1, SyntaxProperty::StringDecoded),
        CountPred::gt(2_usize),
    ));
    assert_eq!(star_reachable, rust_reachable);
}

#[test]
fn equiv_recursive_params_and_guard_rejections() {
    let inner = BTreeMap::from([
        (
            ParamKey::from("names"),
            ParamValue::List(vec![ParamValue::from("alpha"), ParamValue::from("beta")]),
        ),
        (ParamKey::from("min_count"), ParamValue::from(3_i64)),
        (ParamKey::from("enabled"), ParamValue::True),
    ]);
    let params = BTreeMap::from([(ParamKey::from("policy"), ParamValue::Map(inner))]);
    let star_param_query = eval_star_with_params(
        r#"
cfg = params["policy"]
sel = select.ast("call-expression", text = cfg["names"])
QUERY = query(sel.count(child("argument"), gt(cfg["min_count"]))) if cfg["enabled"] else query(sel)
"#,
        params,
    )
    .expect("recursive List/Map param query builds");
    let rust_param_query = Query::of(
        Selector::ast("call-expression")
            .bind(var(1))
            .text_in(["alpha", "beta"])
            .count(
                Branch::child(Selector::ast("argument").bind(var(2))),
                CountBound::more_than(3_usize),
            ),
    );
    assert_eq!(star_param_query, rust_param_query);

    for bad_source in [
        "a = select.ast(\"id\")\nb = select.ast(\"id\")\nQUERY = query(a.join(b, on = \"text\"))",
        "QUERY = query(select.ast(\"id\").group_by(\"text\").count(gt(1)))",
        "QUERY = query(select.relation(\"ext\"))",
        "QUERY = query(select.ast(\"id\").lang(\"rust\"))",
        "a = select.ast(\"id\")\nb = select.ast(\"id\")\nQUERY = query(a.has(b))",
        "a = select.ast(\"id\")\nb = select.ast(\"id\")\nQUERY = query(a.no(b))",
    ] {
        assert!(matches!(
            eval_star_with_params(bad_source, BTreeMap::new()),
            Err(BindingError::Evaluation(_))
        ));
    }
}
