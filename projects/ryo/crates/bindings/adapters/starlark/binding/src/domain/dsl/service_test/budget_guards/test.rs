//! Adversarial proofs for line-navigation kind refusal, pre-allocation arg caps, and 32 MiB payload accounting.

use instrumentation::Off;
use ryo::query::RuleId;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort as _;
use ryo_bindings::binding::types::{LoadedRules, Request, ScriptEntry, ScriptFile, Source};
use std::collections::BTreeMap;

fn load_one(source: &str) -> Result<LoadedRules, BindingError> {
    let service = crate::factory::new(Off);
    service.load(Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("budget/r0"),
            path: ScriptFile::from("rules/r0.star"),
            source: Source::from(source),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    })
}

#[test]
fn line_navigation_rejects_ast_kind_filters_without_wildcard_substitution() {
    let prev_kind = load_one(r#"QUERY = query(select.line().prev("ident"))"#);
    assert!(
        matches!(&prev_kind, Err(BindingError::Evaluation(detail)) if detail.0.contains("does not accept AST node kind filters")),
        "select.line().prev(\"ident\") must fail loudly instead of substituting wildcard, got {prev_kind:?}"
    );

    let next_kind = load_one(r#"QUERY = query(select.line().next("ident"))"#);
    assert!(
        matches!(&next_kind, Err(BindingError::Evaluation(detail)) if detail.0.contains("does not accept AST node kind filters")),
        "select.line().next(\"ident\") must fail loudly instead of substituting wildcard, got {next_kind:?}"
    );

    let branch_kind = load_one(r#"QUERY = query(select.line().has(prev("ident")))"#);
    assert!(
        matches!(&branch_kind, Err(BindingError::Evaluation(detail)) if detail.0.contains("does not accept AST node kind filters")),
        "select.line().has(prev(\"ident\")) must fail loudly instead of substituting wildcard, got {branch_kind:?}"
    );

    let valid_line_nav = load_one(r#"QUERY = query(select.line().prev(text = ""))"#);
    assert!(
        valid_line_nav.is_ok(),
        "wildcard line navigation must still succeed, got {valid_line_nav:?}"
    );
}

#[test]
fn repeated_with_fields_has_cond_glob_fields_and_not_enforce_32mib_budget() {
    // Passing small controls verify each construction succeeds well below 32 MiB.
    let small_ok = load_one(
        r#"
def _build():
    s = select.ast("ident")
    g = select.glob("*.rs")
    e = lower("x" * 16384)
    c = s.text.is_(e)
    a = [s.with_fields(k = e) for _ in range(5)]
    b = [s.has(c) for _ in range(5)]
    d = [g.with_fields(k = e) for _ in range(5)]
    m = [not_(e) for _ in range(5)]
    return query(s) if len(a) + len(b) + len(d) + len(m) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        small_ok.is_ok(),
        "small control under 32 MiB must succeed, got {small_ok:?}"
    );

    let sel_fields_bomb = load_one(
        r#"
def _build():
    s = select.ast("ident")
    e = lower("x" * 16384)
    xs = [s.with_fields(k = e) for _ in range(2500)]
    return query(s) if len(xs) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&sel_fields_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "[s.with_fields(k = e) for _ in range(2500)] must fail with native allocation budget, got {sel_fields_bomb:?}"
    );

    let has_cond_bomb = load_one(
        r#"
def _build():
    s = select.ast("ident")
    c = s.text.is_(lower("x" * 16384))
    xs = [s.has(c) for _ in range(2500)]
    return query(s) if len(xs) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&has_cond_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "[s.has(c) for _ in range(2500)] must fail with native allocation budget, got {has_cond_bomb:?}"
    );

    let glob_fields_bomb = load_one(
        r#"
def _build():
    g = select.glob("*.rs")
    e = lower("x" * 16384)
    xs = [g.with_fields(k = e) for _ in range(2500)]
    return query(g) if len(xs) > 0 else query(g)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&glob_fields_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "[g.with_fields(k = e) for _ in range(2500)] must fail with native allocation budget, got {glob_fields_bomb:?}"
    );

    let not_expr_bomb = load_one(
        r#"
def _build():
    s = select.ast("ident")
    e = lower("x" * 16384)
    xs = [not_(e) for _ in range(2500)]
    return query(s) if len(xs) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&not_expr_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "[not_(e) for _ in range(2500)] must fail with native allocation budget, got {not_expr_bomb:?}"
    );
}

#[test]
fn large_lang_name_cross_keys_and_huge_varargs_enforce_pre_allocation_caps() {
    let lang_bomb = load_one(
        r#"
s = select.lang("x" * 16384).ast("ident")
QUERY = query([s] * 2500)
"#,
    );
    assert!(
        matches!(&lang_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "select.lang(16KiB).ast() * 2500 must fail with native allocation budget, got {lang_bomb:?}"
    );

    let count_by_bomb = load_one(
        r#"
s = select.ast("ident")
e = lower("x" * 16384)
QUERY = query(s.count(1, by = [e] * 2500))
"#,
    );
    assert!(
        matches!(&count_by_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "s.count(1, by = [e] * 2500) must fail with native allocation budget, got {count_by_bomb:?}"
    );

    let cross_on_bomb = load_one(
        r#"
s = select.ast("ident")
e = lower("x" * 16384)
QUERY = query(s.has(s, on = [(e, e)] * 1500))
"#,
    );
    assert!(
        matches!(&cross_on_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "s.has(s, on = [(e, e)] * 1500) must fail with native allocation budget, got {cross_on_bomb:?}"
    );

    let huge_varargs = load_one("QUERY = query(*range(2000000))");
    assert!(
        matches!(&huge_varargs, Err(BindingError::Evaluation(detail)) if detail.0.contains("node unpack budget")),
        "query(*range(2000000)) must fail immediately before reserving args vec, got {huge_varargs:?}"
    );
}

#[test]
fn wrapper_through_child_count_tuple_and_self_ref_wide_container_enforce_caps() {
    let small_ok = load_one(
        r#"
s = select.ast("fn").child("name", through = "paren")
e = child_count(s, "ident")
t = tuple_(e, lower("ok"))
QUERY = query(s.count(1, by = [t]))
"#,
    );
    assert!(
        small_ok.is_ok(),
        "small control for through/child_count/tuple_ must succeed, got {small_ok:?}"
    );

    let through_bomb = load_one(
        r#"
s = select.ast("fn").child("name", through = "x" * 16384)
X = query([s] * 2500)
QUERY = query(select.contents()) if X != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&through_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "large through wrapper string amplified 2500x must fail with native allocation budget, got {through_bomb:?}"
    );

    let child_count_bomb = load_one(
        r#"
s = select.ast("fn")
e = child_count(s, "x" * 16384)
X = query(s.count(1, by = [e] * 2500))
QUERY = query(select.contents()) if X != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&child_count_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "child_count(s, 16KiB) amplified in count(by=...) must fail with native allocation budget, got {child_count_bomb:?}"
    );

    let tuple_bomb = load_one(
        r#"
e = lower("x" * 16384)
X = tuple_(*([e] * 2100))
QUERY = query(select.contents()) if X != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&tuple_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "tuple_(*([e] * 2100)) must fail pre-allocation with native allocation budget, got {tuple_bomb:?}"
    );

    let tuple_pair_bomb = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 1250))
b = tuple_(*([e] * 1250))
QUERY = query(select.contents()) if a != None and b != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&tuple_pair_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "two 1250-elem tuples exceeding 32 MiB must fail with native allocation budget, got {tuple_pair_bomb:?}"
    );

    let self_ref_wide = load_one(
        "
xs = [0] * 32700
xs[0] = xs
QUERY = query(xs)
",
    );
    assert!(
        matches!(&self_ref_wide, Err(BindingError::Evaluation(detail)) if detail.0.contains("node unpack budget")),
        "self-referential wide container must fail immediately on queued-node budget, got {self_ref_wide:?}"
    );
}

#[test]
fn split_ledger_arith_both_halves_pass_alone_and_fail_combined() {
    let service = crate::factory::new(Off);
    let libraries = BTreeMap::from([(
        ScriptFile::from("lib/shared.star"),
        Source::from("LIB_SELECTOR = select.ast(\"ident\")\nLIB_EXPR = LIB_SELECTOR.text\n"),
    )]);
    let run_with_lib = |id: &str, src: &str| {
        service.load(Request {
            entries: vec![ScriptEntry {
                id: RuleId::from(id),
                path: ScriptFile::from("rules/split.star"),
                source: Source::from(src),
                params: BTreeMap::new(),
            }],
            libraries: libraries.clone(),
        })
    };

    let frozen_half = run_with_lib(
        "unified/frozen-half",
        r#"
load("lib/shared.star", "LIB_EXPR")
def _build():
    s = select.ast("ident")
    big = "x" * 16384
    a = [LIB_EXPR + big for _ in range(600)]
    return query(s) if len(a) > 0 else query(s)
QUERY = _build()
"#,
    );
    assert!(
        frozen_half.is_ok(),
        "frozen arithmetic half (600 ops) alone must pass under 32 MiB, got {frozen_half:?}"
    );

    let local_half = run_with_lib(
        "unified/local-half",
        r#"
def _build():
    s = select.ast("ident")
    big = "x" * 16384
    b = [s.text + big for _ in range(600)]
    return query(s) if len(b) > 0 else query(s)
QUERY = _build()
"#,
    );
    assert!(
        local_half.is_ok(),
        "local arithmetic half (600 ops) alone must pass under 32 MiB, got {local_half:?}"
    );

    let split_combined = run_with_lib(
        "unified/split-combined",
        r#"
load("lib/shared.star", "LIB_EXPR")
def _build():
    s = select.ast("ident")
    big = "x" * 16384
    a = [LIB_EXPR + big for _ in range(600)]
    b = [s.text + big for _ in range(600)]
    return query(s) if len(a) + len(b) > 0 else query(s)
QUERY = _build()
"#,
    );
    assert!(
        matches!(&split_combined, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "combined frozen (600) + local (600) exceeding 32 MiB must fail unified ledger, got {split_combined:?}"
    );
}

#[test]
fn frozen_get_attr_both_halves_pass_alone_and_fail_combined() {
    let service = crate::factory::new(Off);
    let libraries = BTreeMap::from([(
        ScriptFile::from("lib/shared.star"),
        Source::from("LIB_SELECTOR = select.ast(\"ident\")\nLIB_EXPR = LIB_SELECTOR.text\n"),
    )]);
    let run_with_lib = |id: &str, src: &str| {
        service.load(Request {
            entries: vec![ScriptEntry {
                id: RuleId::from(id),
                path: ScriptFile::from("rules/split_attr.star"),
                source: Source::from(src),
                params: BTreeMap::new(),
            }],
            libraries: libraries.clone(),
        })
    };

    let frozen_warm_only = run_with_lib(
        "unified/frozen-warm-only",
        r#"
load("lib/shared.star", "LIB_SELECTOR", "LIB_EXPR")
def _build():
    big = "x" * 16384
    warm = [LIB_EXPR + big for _ in range(900)]
    return query(LIB_SELECTOR) if len(warm) > 0 else query(LIB_SELECTOR)
QUERY = _build()
"#,
    );
    assert!(
        frozen_warm_only.is_ok(),
        "frozen arithmetic warm half alone must pass under 32 MiB, got {frozen_warm_only:?}"
    );

    let frozen_attrs_only = run_with_lib(
        "unified/frozen-attrs-only",
        r#"
load("lib/shared.star", "LIB_SELECTOR")
def _build():
    attrs = [LIB_SELECTOR.text for _ in range(60000)]
    return query(LIB_SELECTOR) if len(attrs) > 0 else query(LIB_SELECTOR)
QUERY = _build()
"#,
    );
    assert!(
        frozen_attrs_only.is_ok(),
        "frozen get_attr half alone must pass under 32 MiB, got {frozen_attrs_only:?}"
    );

    let frozen_attr_combined = run_with_lib(
        "unified/frozen-attr-combined",
        r#"
load("lib/shared.star", "LIB_SELECTOR", "LIB_EXPR")
def _build():
    big = "x" * 16384
    warm = [LIB_EXPR + big for _ in range(900)]
    attrs = [LIB_SELECTOR.text for _ in range(60000)]
    return query(LIB_SELECTOR) if len(warm) + len(attrs) > 0 else query(LIB_SELECTOR)
QUERY = _build()
"#,
    );
    assert!(
        matches!(&frozen_attr_combined, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "combined frozen warm + frozen get_attr exceeding 32 MiB must fail unified ledger, got {frozen_attr_combined:?}"
    );
}

#[test]
fn flow_selector_path_count_and_path_before_enforce_32mib_budget() {
    let small_ok = load_one(
        r#"
fs = flow_selector("ident")
pc = path_count("missing", [fs])
pb = path_before("ret", "child_k", "parent_k")
s = select.ast("fn").has(pc, pb)
QUERY = query(s)
"#,
    );
    assert!(
        small_ok.is_ok(),
        "small control for flow_selector/path_count/path_before must pass, got {small_ok:?}"
    );

    let path_count_bomb = load_one(
        r#"
fs = flow_selector("x" * 16384)
pc = path_count("missing", [fs] * 2500)
QUERY = query(select.contents()) if pc != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&path_count_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "path_count amplifying 16KiB flow_selector 2500x must fail with native allocation budget, got {path_count_bomb:?}"
    );

    let path_before_query_bomb = load_one(
        r#"
pb = path_before("x" * 16384, "y" * 16384, "z" * 16384)
s = select.ast("fn").has(pb)
X = query([s] * 2500)
QUERY = query(select.contents()) if X != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&path_before_query_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "path_before amplified 2500x through query arms must fail with native allocation budget, got {path_before_query_bomb:?}"
    );

    let repeated_has_flow_bomb = load_one(
        r#"
pb = path_before("x" * 16384, "y" * 16384, "z" * 16384)
s = select.ast("fn")
xs = [s.has(pb) for _ in range(500)]
QUERY = query(s) if len(xs) > 0 else query(s)
"#,
    );
    assert!(
        matches!(&repeated_has_flow_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "repeated s.has(path_before(...)) must fail with native allocation budget, got {repeated_has_flow_bomb:?}"
    );
}

#[test]
fn unary_binary_raw_tuple_and_series_enforce_remaining_budget_without_double_clones() {
    let small_ok = load_one(
        r#"
e = lower("small")
a = tuple_(e, e)
b = a + 1
c = lower(a)
d = lower((e, e))
sv = series_value(a)
sd = series_diff(sv, sv)
QUERY = query(select.ast("ident").has(b.is_(c), d.is_(maximum(sd))))
"#,
    );
    assert!(
        small_ok.is_ok(),
        "small control for unary/binary/raw-tuple/series must pass, got {small_ok:?}"
    );

    let arith_over_remaining = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 1100))
b = a + 1
QUERY = query(select.contents()) if b != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&arith_over_remaining, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "a + 1 exceeding remaining budget must fail before cloning a, got {arith_over_remaining:?}"
    );

    let arith_three_copies = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 950))
b = a + 1
c = a + 1
QUERY = query(select.contents()) if b != None and c != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&arith_three_copies, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "three 15 MiB tuple copies must fail unified 32 MiB budget, got {arith_three_copies:?}"
    );

    let unary_over_remaining = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 1100))
b = lower(a)
QUERY = query(select.contents()) if b != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&unary_over_remaining, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "lower(a) exceeding remaining budget must fail before cloning a, got {unary_over_remaining:?}"
    );

    let raw_tuple_over_remaining = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 950))
b = lower((e,) * 1250)
QUERY = query(select.contents()) if a != None and b != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&raw_tuple_over_remaining, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "lower((e,) * 1250) after 15 MiB tuple must fail pre-clone against remaining budget, got {raw_tuple_over_remaining:?}"
    );

    let raw_tuple_single_over = load_one(
        r#"
e = lower("x" * 16384)
b = lower((e,) * 2100)
QUERY = query(select.contents()) if b != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&raw_tuple_single_over, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "lower((e,) * 2100) exceeding 32 MiB must fail pre-clone, got {raw_tuple_single_over:?}"
    );

    let series_over_remaining = load_one(
        r#"
e = lower("x" * 16384)
a = series_value(tuple_(*([e] * 1100)))
b = series_diff(a, a)
QUERY = query(select.contents()) if b != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&series_over_remaining, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "series_diff exceeding remaining budget must fail pre-clone, got {series_over_remaining:?}"
    );
}

#[test]
fn nested_container_node_cap_excludes_internal_build_frames() {
    let flat_exact_cap = load_one(
        r#"
m = not_(["x"] * 32767)
QUERY = query(select.ast("ident", text = m))
"#,
    );
    assert!(
        flat_exact_cap.is_ok(),
        "not_(['x'] * 32767) has exactly 32768 user nodes and must succeed, got {flat_exact_cap:?}"
    );

    let nested_exact_cap = load_one(
        r#"
m = not_([["x"] * 32766])
QUERY = query(select.contents()) if m != None else query(select.contents())
"#,
    );
    assert!(
        nested_exact_cap.is_ok(),
        "not_([['x'] * 32766]) has exactly 32768 user nodes (excluding build markers) and must succeed, got {nested_exact_cap:?}"
    );

    let nested_one_over = load_one(
        r#"
m = not_([["x"] * 32767])
QUERY = query(select.contents()) if m != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&nested_one_over, Err(BindingError::Evaluation(detail)) if detail.0.contains("node unpack budget")),
        "not_([['x'] * 32767]) has 32769 user nodes and must fail node unpack budget, got {nested_one_over:?}"
    );
}

#[test]
fn line_scope_and_unless_exclusion_arms_enforce_32mib_budget() {
    let small_ok = load_one(
        r#"
a = select.line(inside = "comment")
b = select.lang("python").line(outside = "comment")
c = select.glob("*.py").line(inside = "comment")
QUERY = query([a, b, c], unless = a)
"#,
    );
    assert!(
        small_ok.is_ok(),
        "small control for line(inside/outside) and unless must succeed, got {small_ok:?}"
    );

    let plain_line_bomb = load_one(
        r#"
s = select.line(inside = "x" * 16384)
X = query([s] * 2500)
QUERY = query(select.contents()) if X != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&plain_line_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "plain select.line(inside=16KiB) amplified 2500x must fail native budget, got {plain_line_bomb:?}"
    );

    let lang_line_bomb = load_one(
        r#"
s = select.lang("python").line(outside = "x" * 16384)
X = query([s] * 2500)
QUERY = query(select.contents()) if X != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&lang_line_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "lang-scoped line(outside=16KiB) amplified 2500x must fail native budget, got {lang_line_bomb:?}"
    );

    let glob_line_bomb = load_one(
        r#"
s = select.glob("*.py").line(inside = "x" * 16384)
X = query([s] * 2500)
QUERY = query(select.contents()) if X != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&glob_line_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "glob-scoped line(inside=16KiB) amplified 2500x must fail native budget, got {glob_line_bomb:?}"
    );

    let unless_line_bomb = load_one(
        r#"
u = select.line(inside = "x" * 16384)
QUERY = query(select.contents(), unless = [u] * 2500)
"#,
    );
    assert!(
        matches!(&unless_line_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "unless=[select.line(inside=16KiB)] * 2500 must fail native budget, got {unless_line_bomb:?}"
    );
}

#[test]
fn inline_preds_modifiers_globs_cross_and_pattern_affix_enforce_pre_clone_budget() {
    let small_ok = load_one(
        r#"
e = lower("small")
t = tuple_(e, e)
n = not_(t)
s = select.ast("ident", expression_key = n, static_name = n)
g = select.glob("*.py").with_fields(k = t).ast("ident")
c = select.ast("ident").count(1, by = "text").with_fields(k = t)
p = not_("abc")
cond1 = s.text.matches(p)
cond2 = s.text.starts_with(p)
QUERY = query([s.has(cond1, cond2), g, c])
"#,
    );
    assert!(
        small_ok.is_ok(),
        "small control for inline preds/modifiers/glob/cross/affix must pass, got {small_ok:?}"
    );

    let multi_kwarg_expr_bomb = load_one(
        r#"
e = lower("x" * 16384)
m = tuple_(*([e] * 950))
s = select.ast("ident", text = m, op = m)
QUERY = query(s)
"#,
    );
    assert!(
        matches!(&multi_kwarg_expr_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "multi-kwarg inline expr exceeding cumulative remaining budget must fail, got {multi_kwarg_expr_bomb:?}"
    );

    let multi_kwarg_not_bomb = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 950))
n = not_(a)
s = select.ast("ident", expression_key = n, static_name = n)
QUERY = query(s)
"#,
    );
    assert!(
        matches!(&multi_kwarg_not_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "multi-kwarg not_(big_tuple) inline preds must fail pre-clone, got {multi_kwarg_not_bomb:?}"
    );

    let glob_promote_bomb = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 950))
g = select.glob("*.py").with_fields(k = a)
s = g.ast("ident")
QUERY = query(s)
"#,
    );
    assert!(
        matches!(&glob_promote_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "glob.with_fields(k = a).ast('ident') exceeding remaining budget must fail pre-clone, got {glob_promote_bomb:?}"
    );

    let cross_with_fields_bomb = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 950))
c = select.ast("ident").count(1, by = "text").with_fields(k = a)
c2 = c.with_fields(k2 = a)
QUERY = query(c2)
"#,
    );
    assert!(
        matches!(&cross_with_fields_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "cross.with_fields(k = a) exceeding remaining budget must fail pre-clone, got {cross_with_fields_bomb:?}"
    );
}

#[test]
fn pattern_and_affix_modifiers_enforce_remaining_budget_after_passing_setup() {
    let pattern_setup_ok = load_one(
        r#"
m = not_("x" * 3000000)
e = lower("x" * 16384)
a = tuple_(*([e] * 1050))
s = select.ast("ident")
QUERY = query(s) if a != None and m != None else query(s)
"#,
    );
    assert!(
        pattern_setup_ok.is_ok(),
        "setup with not_(3MB) + 1050-tuple alone must pass under 32 MiB, got {pattern_setup_ok:?}"
    );

    let not_pattern_matches_bomb = load_one(
        r#"
m = not_("x" * 3000000)
e = lower("x" * 16384)
a = tuple_(*([e] * 1050))
s = select.ast("ident")
cond = s.text.matches(m)
QUERY = query(s.has(cond)) if a != None else query(s)
"#,
    );
    assert!(
        matches!(&not_pattern_matches_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "matches(not_(3MB)) exceeding remaining budget must fail pre-clone, got {not_pattern_matches_bomb:?}"
    );

    let not_affix_starts_with_bomb = load_one(
        r#"
m = not_("x" * 3000000)
e = lower("x" * 16384)
a = tuple_(*([e] * 1050))
s = select.ast("ident")
cond = s.text.starts_with(m)
QUERY = query(s.has(cond)) if a != None else query(s)
"#,
    );
    assert!(
        matches!(&not_affix_starts_with_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "starts_with(not_(3MB)) exceeding remaining budget must fail pre-clone, got {not_affix_starts_with_bomb:?}"
    );
}
