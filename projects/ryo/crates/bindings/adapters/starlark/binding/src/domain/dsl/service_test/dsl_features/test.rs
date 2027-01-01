//! SDK feature and module-isolation proofs for `VmStarlarkRustAdapter`.

use instrumentation::Off;
use ryo::query::select::{
    Branch, CountBound, Expr, Flow, FlowOperator, FlowStep, Kinds, NodeVar, PropRef, Property,
    Query, Selector, SpanPoint, SyntaxProperty, ValueMod, WindowSeries, WrapperStep,
};
use ryo::query::{Rule, RuleId};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort as _;
use ryo_bindings::binding::types::{Request, ScriptEntry, ScriptFile, Source};
use std::collections::BTreeMap;

fn entry(rule: &str, path: &str, source: &str) -> ScriptEntry {
    ScriptEntry {
        id: RuleId::from(rule),
        path: ScriptFile::from(path),
        source: Source::from(source),
        params: BTreeMap::new(),
    }
}

fn load_one(source: &str) -> Result<Rule, BindingError> {
    let service = crate::factory::new(Off);
    let rules = service.load(Request {
        entries: vec![entry("test/rule", "rules/test.star", source)],
        libraries: BTreeMap::new(),
    })?;
    Ok(rules.0.into_iter().next().expect("one rule"))
}

fn var(ord: usize) -> NodeVar {
    NodeVar::scoped(0_usize.into(), ord.into())
}

#[test]
fn builds_stage_zero_glob_file_contents_and_lines() {
    let glob_rule = load_one(
        r#"
QUERY = query(
    select.glob(
        "**/*.sh",
        exclude = "**/vendor/**",
        executable = False,
        readable = True,
        module = "tools::*",
        path_matches = ["^scripts/", not_("_bak$")],
    )
)
"#,
    )
    .expect("glob selector builds");
    assert_eq!(
        glob_rule.query,
        Query::of(
            Selector::glob("**/*.sh")
                .exclude("**/vendor/**")
                .forbid_executable()
                .require_readable()
                .module_glob("tools::*")
                .path_matches("^scripts/")
                .path_excludes("_bak$")
                .into_selector()
                .bind(var(1))
        )
    );

    let contents_rule = load_one(
        r##"
QUERY = query(
    select.glob("**/*.txt").contents(
        starts_with = not_("#!"),
        ends_with = "\n",
        matches = r"KEY=\w+",
        capture = r"(KEY=\w+)",
    )
)
"##,
    )
    .expect("contents selector builds");
    assert_eq!(
        contents_rule.query,
        Query::of(
            Selector::glob("**/*.txt")
                .contents()
                .bind(var(2))
                .starts_with(ValueMod::not_("#!"))
                .ends_with("\n")
                .matches(r"KEY=\w+")
                .capture(r"(KEY=\w+)")
        )
    );

    let line_rule = load_one(
        r#"
QUERY = query(
    select.line(outside = "string", matches = r"TODO").prev(text = not_("")).no(next(matches = r"^$"))
)
"#,
    )
    .expect("line selector builds");
    assert_eq!(
        line_rule.query,
        Query::of(
            Selector::line_outside(["string"])
                .bind(var(1))
                .matches("TODO")
                .prev(Kinds::wildcard())
                .bind(var(2))
                .text(ValueMod::not_(""))
                .no(Branch::next(Selector::any().bind(var(3)).matches("^$")))
        )
    );
}

#[test]
fn builds_ast_chaining_modifiers_joins_and_span_bounds() {
    let rule = load_one(
        r#"
lhs = field("left", through = ("paren-expr", "expr"))
rhs = field("right", expression_key = lhs.expression_key, text = not_(["a", "b"]))
tail = before("literal", field_index = lhs.field_index + 1).first()

QUERY = query(
    select.ast("binary-expression", op = not_("!="), line = 10, line_head = True)
        .has(lhs, rhs, tail)
        .no(ancestor("block", outside = "function"))
        .count(child("argument"), gt(1))
        .is_first()
        .span(lhs.line_start, rhs.next_line)
)
"#,
    )
    .expect("ast query builds");

    let (v1, v2, v3, v4, v5, v6) = (var(1), var(2), var(3), var(4), var(5), var(6));
    let lhs = Branch::field("left", Selector::any().bind(v1)).with_through("paren-expr", "expr");
    let rhs = Branch::field(
        "right",
        Selector::any()
            .bind(v2)
            .prop_is(
                Property::Fact(SyntaxProperty::ExpressionKey),
                PropRef::fact(v1, SyntaxProperty::ExpressionKey),
            )
            .text_not_in(["a", "b"]),
    );
    let tail = Branch::before(
        Selector::ast("literal").bind(v3).check(
            Expr::prop(v3, Property::FieldIndex)
                .eq(Expr::prop(v1, Property::FieldIndex).add(Expr::num(1_i64))),
        ),
    )
    .first();
    let expected = Selector::ast("binary-expression")
        .bind(v4)
        .op(ValueMod::not_("!="))
        .line_num(10_usize)
        .line_head()
        .has(lhs)
        .has(rhs)
        .has(tail)
        .no(Branch::ancestor_outside(
            ["function"],
            Selector::ast("block").bind(v5),
        ))
        .count(
            Branch::child(Selector::ast("argument").bind(v6)),
            CountBound::more_than(1_usize),
        )
        .is_first()
        .emit_range(v4, SpanPoint::LineStart(v1), SpanPoint::NextLine(v2));
    assert_eq!(rule.query, Query::of(expected));
}

fn expected_pack_parity_selector(v1: NodeVar, v2: NodeVar, v3: NodeVar) -> Selector {
    let key_text = Expr::text_of(v3);
    Selector::ast("pair")
        .bind(v1)
        .fact_num(SyntaxProperty::ScopeId, ValueMod::not_(0_i64))
        .fact_num(SyntaxProperty::NumericValue, ValueMod::gt(1_i64))
        .fact_in(SyntaxProperty::StaticName, ["x", "y"])
        .after_matching(v1, v2, Property::Fact(SyntaxProperty::StaticName), "pair")
        .with_through_any([
            WrapperStep::field("wrap", "inner"),
            WrapperStep::kind("cast"),
        ])
        .bind(v2)
        .prop_is(
            Property::Fact(SyntaxProperty::StaticName),
            PropRef::fact(v1, SyntaxProperty::StaticName),
        )
        .has(Branch::field("key", Selector::any().bind(v3)))
        .check(Expr::between(v1, v2).matches(","))
        .check(
            key_text
                .clone()
                .strip_suffix("_")
                .strip_prefix("_")
                .lower()
                .char_len()
                .le(Expr::num(40_i64)),
        )
        .check(key_text.prior_count_in_file().ge(Expr::num(1_i64)))
        .check(
            Expr::maximum(
                WindowSeries::start(v1)
                    .difference(WindowSeries::column(v2, SyntaxProperty::NumericValue)),
            )
            .lt(Expr::num(100_i64)),
        )
        .flow_void(v1)
        .emit(v2)
        .keyed(v2, v3)
}

#[test]
fn builds_after_same_through_list_facts_cfg_series_unless_and_suppress() {
    let rule = load_one(
        r#"
root = select.ast("pair", scope_id = not_(0), numeric_value = gt(1), static_name = ["x", "y"])
dup = root.after_same("static_name", "pair", through = [("wrap", "inner"), "cast"])
key_node = field("key")
excl = select.ast("pair", text = "skip")

QUERY = query(
    dup.has(
        key_node,
        between(root, dup).matches(r","),
        char_len(lower(strip_prefix(strip_suffix(key_node.text, "_"), "_"))).is_(le(40)),
        prior_count_in_file(key_node.text).is_(ge(1)),
        maximum(series_diff(series_start(root), series_col(dup, "numeric_value"))).is_(lt(100)),
        flow_void(root),
    ).emit(dup).keyed(key_node),
    unless = excl,
    suppress = suppress_comments(["R1"], r"^// dir:(?P<action>same)", r"R[0-9]+"),
)
"#,
    )
    .expect("full pack-parity query builds");

    let (v1, v2, v3, v4) = (var(1), var(2), var(3), var(4));
    let expected = Query::of(expected_pack_parity_selector(v1, v2, v3))
        .unless(Selector::ast("pair").bind(v4).text("skip"))
        .suppress_comments(["R1"], "^// dir:(?P<action>same)", "R[0-9]+");
    assert_eq!(rule.query, expected);
}

fn check_flow_path_helpers() {
    let flow_rule = load_one(
        r#"
fn_sel = select.ast(
    "fn-decl",
    flow_path = path_count("missing", [flow_selector(["return"], operators = [flow_step_op(0, "==")], selection = 0)]),
)
blk = select.ast("block", flow_path = path_before(["throw"], "expr", "block"))
QUERY = query(
    [fn_sel, blk],
    suppress = suppress_scoped("allow_attr", scope = fn_sel),
)
"#,
    )
    .expect("flow path query builds");
    let (v1, v2) = (var(1), var(2));
    let expected_flow = Query::all([
        Selector::ast("fn-decl").bind(v1).flow(
            v1,
            Flow::missing([FlowStep::kinds(["return"])
                .with_op(0_usize, FlowOperator::Equal)
                .at(0_usize)]),
        ),
        Selector::ast("block")
            .bind(v2)
            .flow(v2, Flow::before(["throw"], "expr", "block")),
    ])
    .suppress_scoped_on("allow_attr", v1);
    assert_eq!(flow_rule.query, expected_flow);
}

fn check_dynamic_affixes_and_tuples() {
    let tuple_dyn = load_one(
        r#"
PAIRS = [("os", "system"), ("sys", "exit")]
call = select.ast("call")
obj = field("object")
attr = field("attr")
QUERY = query(
    call.has(
        obj,
        attr,
        obj.string_decoded.ends_with(concat("/", attr.static_name)),
        obj.text.starts_with(not_(attr.text)),
        tuple_(obj.static_name, attr.static_name).is_(PAIRS),
        tuple_(obj.static_name, attr.static_name).is_(not_(PAIRS)),
    )
)
"#,
    )
    .expect("dynamic affixes and tuple_ membership build");
    let (v1, v2, v3) = (var(1), var(2), var(3));
    let obj_name = Expr::fact(v2, SyntaxProperty::StaticName);
    let attr_name = Expr::fact(v3, SyntaxProperty::StaticName);
    let pairs = Expr::tuple_set([["os", "system"], ["sys", "exit"]]);
    let expected_tuple = Query::of(
        Selector::ast("call")
            .bind(v1)
            .has(Branch::field("object", Selector::any().bind(v2)))
            .has(Branch::field("attr", Selector::any().bind(v3)))
            .check(
                Expr::fact(v2, SyntaxProperty::StringDecoded)
                    .ends_with(Expr::text("/").concat(attr_name.clone())),
            )
            .check(Expr::text_of(v2).not_starts_with(Expr::text_of(v3)))
            .check(Expr::tuple([obj_name.clone(), attr_name.clone()]).is_in(pairs.clone()))
            .check(Expr::tuple([obj_name, attr_name]).not_in(pairs)),
    );
    assert_eq!(tuple_dyn.query, expected_tuple);
}

#[test]
fn builds_flow_path_helpers_dynamic_affixes_tuples_and_per_arm_suppress() {
    check_flow_path_helpers();
    check_dynamic_affixes_and_tuples();
    let (v1, v2, v3, v4) = (var(1), var(2), var(3), var(4));

    let per_arm = load_one(
        r#"
arm1 = select.ast("fn-decl")
arm1_scope = arm1.parent("item")
arm2 = select.ast("let-stmt")
glob_arm = select.glob("**/*.txt").suppress(suppress_scoped("file_ok"))
QUERY = query(
    [
        arm1_scope.emit(arm1).suppress(suppress_scoped("arm1_ok", scope = arm1_scope)),
        arm2,
        glob_arm,
    ],
    suppress = suppress_scoped("default_ok"),
)
"#,
    )
    .expect("per-arm suppress builds");
    let expected_arms = Query::all([
        Selector::ast("fn-decl")
            .bind(v1)
            .parent("item")
            .bind(v2)
            .emit(v1)
            .suppress_scoped_on("arm1_ok", v2),
        Selector::ast("let-stmt").bind(v3),
        Selector::glob("**/*.txt")
            .suppress_scoped("file_ok")
            .into_selector()
            .bind(v4),
    ])
    .suppress_scoped("default_ok");
    assert_eq!(per_arm.query, expected_arms);
}

#[test]
fn enforces_per_rule_module_isolation_shadowing_params_and_determinism() {
    let service = crate::factory::new(Off);
    let pad = "# schedule first on all 4 LPT workers\n".repeat(4);
    let load_pack = |entries| {
        service.load(Request {
            entries,
            libraries: BTreeMap::new(),
        })
    };
    let with_warmed = |prefix: &str, warm_body: &str, tail_src: &str| {
        let mut list: Vec<ScriptEntry> = (0_usize..4)
            .map(|i| {
                entry(
                    &format!("{prefix}/ok{i}"),
                    &format!("r/{prefix}{i}.star"),
                    &format!("{pad}{warm_body}"),
                )
            })
            .collect();
        list.push(entry(
            &format!("{prefix}/tail"),
            &format!("r/{prefix}_t.star"),
            tail_src,
        ));
        list
    };
    let shadow_rules = service
        .load(Request {
            entries: vec![
                entry(
                    "shadow/len",
                    "r/s_len.star",
                    &format!("{pad}len = 42\nQUERY = query(select.ast(\"ident\", line = len))\n"),
                ),
                entry(
                    "shadow/select",
                    "r/s_sel.star",
                    &format!(
                        "{pad}load(\"lib/mk.star\", \"mk\")\nselect = 1\nQUERY = query(mk(select))\n"
                    ),
                ),
                entry(
                    "shadow/clean",
                    "r/s_clean.star",
                    "QUERY = query(select.ast(\"ident\", line = len([\"a\", \"b\"])))\n",
                ),
            ],
            libraries: BTreeMap::from([(
                ScriptFile::from("lib/mk.star"),
                Source::from("def mk(n):\n    return select.ast(\"ident\", line = n)\n"),
            )]),
        })
        .expect("shadowing builtins/select in earlier rules must not affect later rules");
    assert_eq!(shadow_rules.0.len(), 3);

    let cond_leak = load_pack(with_warmed(
        "cond",
        "x = \"leaked\"\nQUERY = query(select.ast(\"ident\", text = x))\n",
        "if params.get(\"flag\"):\n    x = \"r2\"\nQUERY = query(select.ast(\"ident\", text = x))\n",
    ));
    assert!(matches!(cond_leak, Err(BindingError::Evaluation(_))));

    let omit_err = load_pack(with_warmed(
        "omit",
        "QUERY = query(select.ast(\"ident\"))\n",
        "X = 1\n",
    ))
    .expect_err("omitted QUERY must fail");
    assert!(
        matches!(&omit_err, BindingError::InvalidExport(detail) if detail.0.contains("missing top-level `QUERY` export"))
    );

    let none_err = load_pack(with_warmed(
        "none",
        "QUERY = query(select.ast(\"ident\"))\n",
        "QUERY = None\n",
    ))
    .expect_err("QUERY = None must fail");
    assert!(
        matches!(&none_err, BindingError::InvalidExport(detail) if detail.0.contains("`QUERY` export must be constructed with query(...)"))
    );
}
