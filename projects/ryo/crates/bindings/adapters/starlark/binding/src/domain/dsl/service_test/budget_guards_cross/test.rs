//! Round-14 regression proofs for `StarCross`/`StarReachable` footprints, aggregate 4,096 cond/field caps, and branch/nav preflight.

use crate::factory as runtime_factory;
use instrumentation::Off;
use ryo::query::RuleId;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort as _;
use ryo_bindings::binding::types::{LoadedRules, Request, ScriptEntry, ScriptFile, Source};
use std::collections::BTreeMap;

fn load_one(source: &str) -> Result<LoadedRules, BindingError> {
    let loader = runtime_factory::new(Off);
    loader.load(Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("test/r14-budget"),
            path: ScriptFile::from("rules/r14_budget.star"),
            source: Source::from(source),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    })
}

#[test]
fn cross_file_count_and_has_enforce_node_and_byte_caps() {
    let count_by_node_bomb = load_one(
        r#"
def _build():
    s = select.ast("fn")
    for _ in range(100):
        s = s.is_only()
    return query([s.count(1, by = "text")] * 1200)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&count_by_node_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "count_by repeated 1200x over 201-node selector must reject with ERR_LOWER_NODES, got {count_by_node_bomb:?}"
    );

    let cross_has_node_bomb = load_one(
        r#"
def _build():
    s = select.ast("fn")
    for _ in range(500):
        s = s.is_only()
    c = s.has(s, on = "text")
    return query([c] * 100)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&cross_has_node_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "cross-file has(..., on='text') repeated 100x over 1001-node selectors must reject with ERR_LOWER_NODES, got {cross_has_node_bomb:?}"
    );

    let cross_has_single_pair_over_cap = load_one(
        r#"
def _build():
    s = select.ast("fn")
    for _ in range(1050):
        s = s.is_only()
    c = s.has(s, on = "text")
    return query(c)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&cross_has_single_pair_over_cap, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "cross-file has summing 2101 + 2101 = 4202 nodes must reject before materializing, got {cross_has_single_pair_over_cap:?}"
    );

    let cross_heavy_byte_budget = load_one(
        r#"
s = select.ast("fn").with_fields(k = "x" * 16384)
c = s.count(1, by = "text")
QUERY = query([c] * 2500)
"#,
    );
    assert!(
        matches!(&cross_heavy_byte_budget, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "heavy-payload StarCross under 4096 nodes must reject with ERR_NATIVE_BUDGET, got {cross_heavy_byte_budget:?}"
    );
}

#[test]
fn cross_file_without_cycles_and_reachable_propagate_full_footprint() {
    let other_cross_variants = [
        (
            "without",
            r#"
def _build():
    s = select.ast("fn")
    for _ in range(100):
        s = s.is_only()
    c = s.no(s, on = "text")
    return query([c] * 20)

QUERY = _build()
"#,
        ),
        (
            "cycles",
            r#"
def _build():
    s = select.ast("fn")
    for _ in range(100):
        s = s.is_only()
    c = s.cycles(from_ = "text", to = "text")
    return query([c] * 30)

QUERY = _build()
"#,
        ),
        (
            "reachable_count",
            r#"
def _build():
    s = select.ast("fn")
    for _ in range(100):
        s = s.is_only()
    c = s.reachable(from_ = "text", to = "text").count(1)
    return query([c] * 30)

QUERY = _build()
"#,
        ),
    ];
    for (label, src) in other_cross_variants {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
            "cross-file variant `{label}` must propagate arena node count and reject with ERR_LOWER_NODES, got {rej:?}"
        );
    }

    let small_cross_control = load_one(
        r#"
a = select.ast("fn")
b = select.ast("ident")
QUERY = query([
    a.count(1, by = "text"),
    a.has(b, on = "text"),
    a.no(b, on = "text"),
    a.cycles(from_ = "text", to = "text"),
    a.reachable(from_ = "text", to = "text").count(1),
])
"#,
    );
    assert!(
        small_cross_control.is_ok(),
        "small cross-file control covering all 5 forms must succeed, got {small_cross_control:?}"
    );
}

#[test]
fn query_enforces_4096_cond_and_field_caps_flow_void_and_independent_cond_byte_budget() {
    let flow_void_pos = load_one(
        r#"
def _build():
    s = select.ast("fn")
    for _ in range(129):
        s = s.flow_void()
    return query([s] * 3100)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&flow_void_pos, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "129 flow_void() repeated 3100x in positive arms must reject in Phase-1 preflight, got {flow_void_pos:?}"
    );

    let flow_void_unless = load_one(
        r#"
def _build():
    s = select.ast("fn")
    for _ in range(129):
        s = s.flow_void()
    return query(select.contents(), unless = [s] * 3100)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&flow_void_unless, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "129 flow_void() repeated 3100x in unless exclusions must reject in Phase-1 preflight, got {flow_void_unless:?}"
    );

    let heavy_cond_byte_budget = load_one(
        r#"
s = select.ast("fn")
c = s.text.is_("x" * 16384)
QUERY = query([s.has(c)] * 2048)
"#,
    );
    assert!(
        matches!(&heavy_cond_byte_budget, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "2048 heavy-payload conditions (<= 4096 cap) must reject via ERR_NATIVE_BUDGET independently, got {heavy_cond_byte_budget:?}"
    );

    let fields_4096_ok = load_one(
        r#"
s = select.ast("fn").with_fields(a = 1, b = 2)
QUERY = query([s] * 2048)
"#,
    );
    assert!(
        fields_4096_ok.is_ok(),
        "2048 x 2 fields (= 4096) must succeed at MAX_LOWER_FIELDS boundary, got {fields_4096_ok:?}"
    );
    let fields_4098_reject = load_one(
        r#"
s = select.ast("fn").with_fields(a = 1, b = 2)
QUERY = query([s] * 2049)
"#,
    );
    assert!(
        matches!(&fields_4098_reject, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "2049 x 2 fields (= 4098 > 4096) must reject, got {fields_4098_reject:?}"
    );

    let conds_4096_ok = load_one(
        r#"
s = select.ast("fn")
c = s.text.is_("a")
QUERY = query([s.has(c, c)] * 2048)
"#,
    );
    assert!(
        conds_4096_ok.is_ok(),
        "2048 x 2 conds (= 4096) must succeed at MAX_LOWER_CONDS boundary, got {conds_4096_ok:?}"
    );
    let conds_4098_reject = load_one(
        r#"
s = select.ast("fn")
c = s.text.is_("a")
QUERY = query([s.has(c, c)] * 2049)
"#,
    );
    assert!(
        matches!(&conds_4098_reject, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "2049 x 2 conds (= 4098 > 4096) must reject, got {conds_4098_reject:?}"
    );
}

#[test]
fn branch_starter_and_chained_nav_preflight_combined_through_and_inline_preds_before_allocating() {
    let mixed_through_pred_bombs = [
        (
            "branch_direct_tuple_and_text",
            r#"
QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 300]
b = child("ident", through = ("fn", None, {"text": t}), text = "x" * 300)
"#,
        ),
        (
            "branch_list_tuple_and_text",
            r#"
QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 300]
b = child("ident", through = [("fn", None, {"text": t})], text = "x" * 300)
"#,
        ),
        (
            "chained_nav_direct_tuple_and_text",
            r#"
QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 300]
s = select.ast("fn").child("ident", through = ("fn", None, {"text": t}), text = "x" * 300)
"#,
        ),
    ];
    for (label, src) in mixed_through_pred_bombs {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
            "{label} must reject in Phase-1 whole-call preflight before allocating WrapperStep, got {rej:?}"
        );
    }

    let mixed_control_ok = load_one(
        r#"
b = child("ident", through = ("fn", None, {"text": ["a", "b"]}), text = "foo")
s = select.ast("fn").child("ident", through = ("fn", None, {"text": ["a"]}), text = "bar").has(b)
QUERY = query(s)
"#,
    );
    assert!(
        mixed_control_ok.is_ok(),
        "small mixed through + inline text control must succeed, got {mixed_control_ok:?}"
    );
}

#[test]
fn disjunctive_check_any_enforces_cond_cap_and_short_literal_cond_slot_budget() {
    let cond_cap_cases = [
        (
            "starts_with_30000",
            r#"s = select.ast("fn", starts_with = ["x"] * 30000)
QUERY = query([s] * 10)"#,
        ),
        (
            "ends_with_30000",
            r#"s = select.ast("fn", ends_with = ["x"] * 30000)
QUERY = query([s] * 10)"#,
        ),
        (
            "matches_30000",
            r#"s = select.ast("fn", matches = ["x"] * 30000)
QUERY = query([s] * 10)"#,
        ),
        (
            "not_starts_with_5000",
            r#"s = select.ast("fn", starts_with = not_(["x"] * 5000))
QUERY = query(s)"#,
        ),
        (
            "starts_with_2000_x_3_arms",
            r#"s = select.ast("fn", starts_with = ["x"] * 2000)
QUERY = query([s] * 3)"#,
        ),
    ];
    for (label, src) in cond_cap_cases {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
            "disjunctive/negated affix `{label}` must reject with ERR_LOWER_NODES, got {rej:?}"
        );
    }

    // Discriminating Codex P2-3 proof: 1-byte literal `"x"` hits ERR_NATIVE_BUDGET purely from CheckAny Cond-slot pricing.
    let short_cond_slot_budget = load_one(
        r#"
xs = [select.ast("fn", starts_with = ["x"] * 2049) for _ in range(60)]
QUERY = query(xs[0])
"#,
    );
    assert!(
        matches!(&short_cond_slot_budget, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "short-literal CheckAny Cond-slot pricing must hit ERR_NATIVE_BUDGET independently of large strings, got {short_cond_slot_budget:?}"
    );

    let small_ok = load_one(
        r#"
s = select.ast("fn", starts_with = ["foo", "bar"], ends_with = not_(["baz", "qux"]))
QUERY = query(s)
"#,
    );
    assert!(
        small_ok.is_ok(),
        "small disjunctive/negated affix control must succeed, got {small_ok:?}"
    );
}

#[test]
fn multi_key_cross_joins_and_variadic_has_no_preflight_within_limits() {
    let budget_cases = [
        (
            "cross_has_30000_keys",
            r#"s = select.ast("fn")
c = s.has(s, on = ["text"] * 30000)
QUERY = query([c] * 10)"#,
        ),
        (
            "count_by_30000_keys",
            r#"s = select.ast("fn")
c = s.count(1, by = ["text"] * 30000)
QUERY = query([c] * 25)"#,
        ),
        (
            "variadic_has_2048_heavy_conds",
            r#"s = select.ast("fn")
c = s.text.is_("x" * 16384)
QUERY = query(s.has(*([c] * 2048)))"#,
        ),
        (
            "cross_with_fields_heavy",
            r#"s = select.ast("fn")
c = s.has(s, on = "text").with_fields(k = "x" * 16384)
QUERY = query([c] * 2500)"#,
        ),
    ];
    for (label, src) in budget_cases {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
            "`{label}` must reject with ERR_NATIVE_BUDGET, got {rej:?}"
        );
    }

    let node_cap_cases = [
        (
            "variadic_no_5000_branches",
            r#"s = select.ast("fn")
b = child("ident")
QUERY = query(s.no(*([b] * 5000)))"#,
        ),
        (
            "variadic_has_5000_short_conds",
            r#"s = select.ast("fn")
c = s.text.is_("a")
QUERY = query(s.has(*([c] * 5000)))"#,
        ),
        (
            "cross_with_fields_4098_cap",
            r#"s = select.ast("fn")
c = s.count(1, by = "text").with_fields(a = 1, b = 2)
QUERY = query([c] * 2049)"#,
        ),
    ];
    for (label, src) in node_cap_cases {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
            "`{label}` must reject with ERR_LOWER_NODES, got {rej:?}"
        );
    }

    let controls_ok = load_one(
        r#"
s = select.ast("fn")
c_has = s.has(s, on = ["text", "file"]).with_fields(a = 1)
c_cnt = s.count(1, by = ["text", "file"]).with_fields(b = 2)
s_var = s.has(s.text.is_("a"), child("ident")).no(child("comment"), child("err"))
QUERY = query([c_has, c_cnt, s_var])
"#,
    );
    assert!(
        controls_ok.is_ok(),
        "small multi-key cross, cross with_fields, and variadic has/no controls must succeed, got {controls_ok:?}"
    );
}

#[test]
fn nav_preflight_upper_bounds_affix_and_ordered_line_and_defers_field_axis() {
    let nav_budget_cases = [
        (
            "through_plus_starts_with_list",
            r#"QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 100]
b = child("ident", through = ("fn", None, {"text": t}), starts_with = ["x", "y"])"#,
        ),
        (
            "through_plus_ordered_line",
            r#"QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 1240]
b = child("ident", through = ("fn", None, {"text": t}), line = gt(1))"#,
        ),
        (
            "field_starter_deferred_axis",
            r#"QUERY = query(select.contents())
a = "a" * 6350000
t = ["x" * 11130] * 1000
b = field(a, through = ("fn", None, {"text": t}))"#,
        ),
        (
            "chained_field_deferred_axis",
            r#"QUERY = query(select.contents())
a = "a" * 6350000
t = ["x" * 11130] * 1000
s = select.ast("fn").field(a, through = ("fn", None, {"text": t}))"#,
        ),
    ];
    for (label, src) in nav_budget_cases {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
            "nav preflight case `{label}` must reject with ERR_NATIVE_BUDGET, got {rej:?}"
        );
    }

    let field_base_ok = load_one(
        r#"
a = "a" * 6350000
t = ["x" * 11130] * 1000
QUERY = query(select.contents())
"#,
    );
    assert!(
        field_base_ok.is_ok(),
        "6.35 MB + 1000-elem list setup without field(...) must succeed so rejection proves field preflight, got {field_base_ok:?}"
    );

    let ok_ctrl = load_one(
        r#"
b = field("callee", starts_with = ["a", "b"], line = gt(1))
s = select.ast("call").field("callee", line = gt(0)).has(b)
QUERY = query(s)
"#,
    );
    assert!(
        ok_ctrl.is_ok(),
        "small field + starts_with + ordered line control must succeed, got {ok_ctrl:?}"
    );
}

#[test]
fn round16_affix_slot_step_handle_glob_line_preflight_and_cumulative_conds() {
    let budget_cases = [
        (
            "negated_affix_4096_x_100",
            r#"m = not_(["x"] * 4096)
xs = [select.ast("fn", starts_with = m) for _ in range(100)]
QUERY = query(xs[0])"#,
        ),
        (
            "variadic_no_4095_x_36",
            r#"s = select.ast("fn")
b = child("ident")
xs = [s.no(*([b] * 4095)) for _ in range(36)]
QUERY = query(xs[0])"#,
        ),
    ];
    for (label, src) in budget_cases {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
            "Round-16 `{label}` must reject with native allocation budget under 32 MiB, got {rej:?}"
        );
    }

    let cond_cap_cases = [
        (
            "glob_ast_14mb_kinds_and_5000_affix",
            r#"QUERY = query(select.glob("*.rs").ast(["x" * 10000] * 1400, starts_with = ["y"] * 5000))"#,
        ),
        (
            "select_line_14mb_inside_and_5000_affix",
            r#"QUERY = query(select.line(inside = ["x" * 10000] * 1400, starts_with = ["y"] * 5000))"#,
        ),
        (
            "glob_line_14mb_inside_and_5000_affix",
            r#"QUERY = query(select.glob("*.rs").line(inside = ["x" * 10000] * 1400, starts_with = ["y"] * 5000))"#,
        ),
        (
            "cumulative_three_affix_kwargs_6144",
            r#"QUERY = query(select.ast("fn", starts_with = ["x"] * 2048, ends_with = ["x"] * 2048, matches = ["x"] * 2048))"#,
        ),
        (
            "chained_nav_cumulative_conds_4097",
            r#"s = select.ast("fn", starts_with = ["x"] * 2048)
QUERY = query(s.child("ident", starts_with = ["y"] * 2049))"#,
        ),
    ];
    for (label, src) in cond_cap_cases {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
            "Round-16 `{label}` must reject in Phase-1 preflight with ERR_LOWER_NODES, got {rej:?}"
        );
    }

    let post_clone_cross_ok = load_one(
        r#"
s = select.ast("fn")
c = s.count(1, by = "text").with_fields(a = 1, b = 2, c = 3, d = 4, e = 5, f = 6, g = 7)
QUERY = query(c.with_fields(h = 8))
"#,
    );
    assert!(
        post_clone_cross_ok.is_ok(),
        "small post-clone StarCross with_fields 7 -> 8 control must succeed, got {post_clone_cross_ok:?}"
    );
}

#[test]
fn round17_exact_pred_vec_cross_key_expr_and_linear_cross_with_fields() {
    let pred_doubling_bomb = load_one(
        r#"
m = not_(["x"] * 4095)
xs = [select.ast("fn", starts_with = m, text = "x") for _ in range(100)]
QUERY = query(xs[0])
"#,
    );
    assert!(
        matches!(&pred_doubling_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "not_(['x']*4095) + text='x' x100 must pre-size exact Vec<AppliedPred> and reject under 32 MiB, got {pred_doubling_bomb:?}"
    );

    let on_pair_literal_bomb = load_one(
        r#"
s = select.ast("fn")
c = s.has(s, on = [("x" * 1000, "x" * 1000)] * 8000)
QUERY = query(c)
"#,
    );
    assert!(
        matches!(&on_pair_literal_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "on=[('x'*1000, 'x'*1000)]*8000 must pass unpack and reject in cross-key preflight, got {on_pair_literal_bomb:?}"
    );

    let round17_controls_ok = load_one(
        r#"
def _build():
    s = select.ast("fn", scope_id = not_(0), text = not_(0))
    c = s.count(1, by = [(1, 2)])
    c = c.with_fields(a = 1, b = 2, c = 3, d = 4, e = 5, f = 6, g = 7)
    c = c.with_fields(h = 8, i = 9, j = 10, k = 11, l = 12, m = 13, n = 14, o = 15)
    for _ in range(25):
        c = c.with_fields(extra = 1)
    return query(c)

QUERY = _build()
"#,
    );
    assert!(
        round17_controls_ok.is_ok(),
        "Round-17 stage-aware preds, tuple by=[(1, 2)], 7->15 multi-doubling, and 25 chained with_fields must succeed, got {round17_controls_ok:?}"
    );
}

#[test]
fn round18_keyed_glob_double_step_and_tuple_expr_node_preflight() {
    let keyed_glob_bomb = load_one(
        r#"
g = select.glob("*")
xs = [keyed(g, g) for _ in range(70000)]
QUERY = query(xs[0])
"#,
    );
    assert!(
        matches!(&keyed_glob_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "repeated keyed(g, g) must charge both glob seed step and keyed step and reject under 32 MiB, got {keyed_glob_bomb:?}"
    );

    let tuple_node_cases = [
        (
            "by_list_tuple_4096",
            r#"
s = select.ast("fn")
QUERY = query(s.count(1, by = [("x" * 3000,) * 4096]))
"#,
        ),
        (
            "distinct_direct_tuple_4096",
            r#"
s = select.ast("fn")
QUERY = query(s.count(1, by = "text", distinct = ("x" * 3000,) * 4096))
"#,
        ),
        (
            "with_fields_direct_tuple_4096",
            r#"
s = select.ast("fn")
QUERY = query(s.with_fields(k = ("x" * 3000,) * 4096))
"#,
        ),
    ];
    for (label, src) in tuple_node_cases {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
            "Round-18 `{label}` must reject in Phase-1 preflight with ERR_LOWER_NODES, got {rej:?}"
        );
    }

    let round18_controls_ok = load_one(
        r#"
g = select.glob("*.rs")
s = select.ast("fn")
QUERY = query([keyed(g, g), s.count(1, by = [["x"]])])
"#,
    );
    assert!(
        round18_controls_ok.is_ok(),
        "Round-18 small keyed(g, g) and by=[['x']] controls must succeed, got {round18_controls_ok:?}"
    );
}

#[test]
fn round19_count_by_distinct_direct_on_and_graph_endpoint_preflight() {
    let two_side_cases = [
        (
            "count_by_distinct_4096",
            r#"
s = select.ast("fn")
QUERY = query(s.count(1, by = [("x" * 3000,) * 4095], distinct = (1,) * 4096))
"#,
        ),
        (
            "direct_on_left_right_4096",
            r#"
s = select.ast("fn")
QUERY = query(s.has(s, on = (("x" * 3000,) * 4095, (1,) * 4096)))
"#,
        ),
        (
            "cycles_from_to_4096",
            r#"
s = select.ast("fn")
QUERY = query(s.cycles(from_ = ("x" * 3000,) * 4095, to = (1,) * 4096))
"#,
        ),
    ];
    for (label, src) in two_side_cases {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
            "Round-19 `{label}` must reject in Phase-1 preflight with ERR_LOWER_NODES before materializing the first side, got {rej:?}"
        );
    }

    let empty_tuple_row = load_one(
        r#"
s = select.ast("fn")
QUERY = query(s.count(1, by = [[["a"], []]]))
"#,
    );
    assert!(
        matches!(&empty_tuple_row, Err(BindingError::Evaluation(detail)) if detail.0.contains("non-empty")),
        "empty tuple-set row must reject during preflight, got {empty_tuple_row:?}"
    );

    let round19_controls_ok = load_one(
        r#"
s = select.ast("fn")
QUERY = query([
    s.count(1, by = [[["a"], "b"]], distinct = "text"),
    s.has(s, on = (s.text, s.text)),
])
"#,
    );
    assert!(
        round19_controls_ok.is_ok(),
        "Round-19 mixed tuple-set + distinct and direct tuple on controls must succeed, got {round19_controls_ok:?}"
    );
}

#[test]
fn round20_bound_prop_phase_one_and_tuple_set_modifier_row_container_budget() {
    let bound_prop_cases = [
        (
            "count_by_distinct_bound_prop",
            r#"
s = select.ast("fn")
QUERY = query(s.count(1, by = [("x" * 3000,) * 4095], distinct = s.line_start))
"#,
        ),
        (
            "direct_on_bound_prop",
            r#"
s = select.ast("fn")
QUERY = query(s.has(s, on = (("x" * 3000,) * 4095, s.line_start)))
"#,
        ),
        (
            "graph_endpoints_bound_prop",
            r#"
s = select.ast("fn")
QUERY = query(s.cycles(from_ = ("x" * 3000,) * 4095, to = s.line_start))
"#,
        ),
    ];
    for (label, src) in bound_prop_cases {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("valid only inside .span")),
            "Round-20 `{label}` must reject AttrProp::Bound in Phase-1 preflight, got {rej:?}"
        );
    }

    let tuple_set_mod_bomb = load_one(
        r#"
s = select.ast("fn")
m = not_([["x"]] * 16000)
xs = [s.text.is_(m) for _ in range(64)]
QUERY = query(s)
"#,
    );
    assert!(
        matches!(&tuple_set_mod_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "not_([['x']]*16000) x 64 must include 24 B/row Vec container cost and reject under 32 MiB, got {tuple_set_mod_bomb:?}"
    );

    let tuple_set_mod_ok = load_one(
        r#"
s = select.ast("fn")
m = not_([["a", "b"], ["c", "d"]])
QUERY = query(s.has(tuple_(s.text, s.text).is_(m)))
"#,
    );
    assert!(
        tuple_set_mod_ok.is_ok(),
        "small tuple-set modifier control must succeed, got {tuple_set_mod_ok:?}"
    );
}
