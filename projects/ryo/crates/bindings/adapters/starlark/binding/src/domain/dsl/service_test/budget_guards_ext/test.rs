//! Regression tests for O(1) `StarBranch`/`StarGlob` cloning, variadic `.no(*b)` budgets, and borrowed pre-checks.

use instrumentation::Off;
use ryo::query::RuleId;
use ryo::query::select::{NodeVar, Query, Selector};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort as _;
use ryo_bindings::binding::types::{LoadedRules, Request, ScriptEntry, ScriptFile, Source};
use std::collections::BTreeMap;

fn load_one(src: &str) -> Result<LoadedRules, BindingError> {
    let service = crate::factory::new(Off);
    service.load(Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("test/r0"),
            path: ScriptFile::from("rules/r0.star"),
            source: Source::from(src),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    })
}

#[test]
fn branch_first_clones_o1_while_query_materialization_enforces_32mib_budget() {
    let shared_branch_ok = load_one(
        r#"
b = child("ident", through = ("x" * 16384, "field"))
xs = [b.first() for _ in range(2500)]
QUERY = query(select.ast("fn").has(xs[0]))
"#,
    );
    assert!(
        shared_branch_ok.is_ok(),
        "repeated b.first() shares immutable axis/path O(1) and must stay under 32 MiB, got {shared_branch_ok:?}"
    );

    let materialized_branch_bomb = load_one(
        r#"
b = child("ident", through = ("x" * 16384, "field"))
s = select.ast("fn").has(b.first())
X = query([s] * 2500)
QUERY = query(select.contents()) if X != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&materialized_branch_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "materializing 2500 arms owning large branch wrapper must fail native budget, got {materialized_branch_bomb:?}"
    );
}

#[test]
fn variadic_no_accumulates_step_links_within_32mib_budget() {
    let small_ok = load_one(
        r#"
s = select.ast("fn")
b = [child("comment")] * 4
QUERY = query(s.no(*b))
"#,
    );
    assert!(
        small_ok.is_ok(),
        "small variadic .no(*b) control must succeed, got {small_ok:?}"
    );

    let variadic_no_bomb = load_one(
        r#"
s = select.ast("fn")
b = [child("comment")] * 4000
xs = [s.no(*b) for _ in range(80)]
QUERY = query(s) if len(xs) > 0 else query(s)
"#,
    );
    assert!(
        matches!(&variadic_no_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "repeated variadic s.no(*([child] * 4000)) must fail native allocation budget, got {variadic_no_bomb:?}"
    );
}

#[test]
fn star_glob_shares_scope_o1_and_enforces_single_materialization_budget() {
    let unless_within_cap = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 625))
g = select.glob("*.rs").with_fields(k = a)
QUERY = query(select.contents(), unless = g)
"#,
    );
    assert!(
        unless_within_cap.is_ok(),
        "625-elem glob unless materializes GlobScope once (3 x 9.8 MiB < 32 MiB) and must succeed, got {unless_within_cap:?}"
    );

    let unless_over_cap = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 750))
g = select.glob("*.rs").with_fields(k = a)
QUERY = query(select.contents(), unless = g)
"#,
    );
    assert!(
        matches!(&unless_over_cap, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "750-elem glob unless exceeding remaining budget must fail pre-clone, got {unless_over_cap:?}"
    );

    let cross_has_glob_over_cap = load_one(
        r#"
e = lower("x" * 16384)
a = tuple_(*([e] * 750))
g = select.glob("*.rs").with_fields(k = a)
QUERY = query(select.contents().has(g, on = "file"))
"#,
    );
    assert!(
        matches!(&cross_has_glob_over_cap, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "select.contents().has(750-elem glob, on='file') must fail pre-clone, got {cross_has_glob_over_cap:?}"
    );
}

#[test]
fn borrowed_arg_prechecks_reject_path_matches_line_ast_glob_and_companion_bombs() {
    let small_ok = load_one(
        r#"
m = not_(["foo", "bar"])
g1 = select.glob("*.rs", path_matches = [m])
g2 = select.glob("*/").has(["Cargo.toml"])
s1 = select.line(inside = ["comment"])
s2 = select.ast(m, text = m, op = m)
QUERY = query([g1, g2, s1, s2])
"#,
    );
    assert!(
        small_ok.is_ok(),
        "small controls for path_matches/line/ast/glob/companion must succeed, got {small_ok:?}"
    );

    let path_matches_bomb = load_one(
        r#"
m = not_(["x" * 16384] * 100)
g = select.glob("*.rs", path_matches = [m] * 1000)
QUERY = query(g)
"#,
    );
    assert!(
        matches!(&path_matches_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "select.glob(path_matches=[not_(1.6MiB)]*1000) must fail pre-allocation, got {path_matches_bomb:?}"
    );

    let line_inside_bomb = load_one(
        r#"
t = ["x" * 16384] * 1500
QUERY = query(select.line(inside = t))
"#,
    );
    assert!(
        matches!(&line_inside_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "select.line(inside=t) must fail pre-allocation, got {line_inside_bomb:?}"
    );

    let ast_kinds_bomb = load_one(
        r#"
t = ["x" * 16384] * 1500
QUERY = query(select.ast(t))
"#,
    );
    assert!(
        matches!(&ast_kinds_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "select.ast(t) must fail pre-allocation, got {ast_kinds_bomb:?}"
    );

    let glob_patterns_bomb = load_one(
        r#"
t = ["x" * 16384] * 1500
QUERY = query(select.glob(t))
"#,
    );
    assert!(
        matches!(&glob_patterns_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "select.glob(t) must fail pre-allocation, got {glob_patterns_bomb:?}"
    );

    let dir_companion_bomb = load_one(
        r#"
t = ["x" * 16384] * 1500
QUERY = query(select.glob("*/").has(t))
"#,
    );
    assert!(
        matches!(&dir_companion_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "select.glob('*/').has(t) must fail pre-allocation, got {dir_companion_bomb:?}"
    );

    let ast_kind_and_preds_bomb = load_one(
        r#"
k = not_(["x" * 16384] * 500)
QUERY = query(select.ast(k, text = k, op = k))
"#,
    );
    assert!(
        matches!(&ast_kind_and_preds_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "select.ast(k, text=k, op=k) exceeding remaining budget must fail pre-allocation, got {ast_kind_and_preds_bomb:?}"
    );
}

#[test]
fn glob_contents_shares_scope_o1_and_streams_path_matches_without_duplicate_copy() {
    let shared_glob_promotions_ok = load_one(
        r#"
g = select.glob("*.rs", exclude = "x" * 16384)
xs = [g.contents() for _ in range(2500)]
QUERY = query(xs[0])
"#,
    );
    assert!(
        shared_glob_promotions_ok.is_ok(),
        "repeated g.contents() shares GlobScopeHandle O(1) and must stay under 32 MiB, got {shared_glob_promotions_ok:?}"
    );

    let materialized_glob_promotions_bomb = load_one(
        r#"
g = select.glob("*.rs", exclude = "x" * 16384)
QUERY = query([g.contents()] * 2500)
"#,
    );
    assert!(
        matches!(&materialized_glob_promotions_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "materializing 2500 g.contents() arms must enforce full payload_bytes under 32 MiB, got {materialized_glob_promotions_bomb:?}"
    );

    let streamed_24mib_glob_ok = load_one(
        r#"
m = not_(["x" * 16384] * 64)
g = select.glob("*.rs", path_matches = [m] * 24)
QUERY = query(select.contents()) if g != None else query(select.contents())
"#,
    );
    assert!(
        streamed_24mib_glob_ok.is_ok(),
        "streaming 24 MiB path_matches directly into GlobScope without duplicate copy must succeed under 32 MiB, got {streamed_24mib_glob_ok:?}"
    );

    let streamed_32mib_glob_bomb = load_one(
        r#"
m = not_(["x" * 16384] * 64)
g = select.glob("*.rs", path_matches = [m] * 32)
QUERY = query(select.contents()) if g != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&streamed_32mib_glob_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "streaming 32 MiB path_matches exceeding 32 MiB budget must fail pre-allocation, got {streamed_32mib_glob_bomb:?}"
    );
}

#[test]
fn all_six_remaining_str_or_list_and_lang_sites_enforce_pre_allocation_budget() {
    let small_controls_ok = load_one(
        r#"
s = select.lang("rust").ast("fn")
b1 = contains("ident", outside = ["comment"])
b2 = child("ident", through = [("paren", "expr", {"text": ["a", "b"]})])
ac = ancestor_count(s, ["block"])
cc = child_count(s, ["ident"])
fs = flow_selector(["call"])
pb = path_before(["ret"], "c", "p")
sup1 = suppress_comments(["r0"], "allow", "entry")
sup2 = audit_comments(["r0"], "allow", "entry")
sup3 = suppress_scoped("r0")
QUERY = query(s.has(b1).has(b2).has(ac.is_(ge(0))).has(cc.is_(ge(0))).has(pb), suppress = sup1) if fs != None and sup2 != None and sup3 != None else query(s)
"#,
    );
    assert!(
        small_controls_ok.is_ok(),
        "small controls for all 6 sites must succeed, got {small_controls_ok:?}"
    );

    let cases: [(&str, &str); 7] = [
        (
            "contains_outside",
            r#"t = ["x" * 16384] * 1500
QUERY = query(select.ast("fn").has(contains("ident", outside = t)))"#,
        ),
        (
            "child_through_dict",
            r#"t = ["x" * 16384] * 1500
QUERY = query(select.ast("fn").has(child("ident", through = [("paren", "expr", {"text": t})])))"#,
        ),
        (
            "child_through_list",
            r#"t = ["x" * 16384] * 1500
QUERY = query(select.ast("fn").has(child("ident", through = t)))"#,
        ),
        (
            "ancestor_count",
            r#"s = select.ast("fn")
t = ["x" * 16384] * 1500
QUERY = query(s.has(ancestor_count(s, t).is_(ge(1))))"#,
        ),
        (
            "flow_selector",
            r#"t = ["x" * 16384] * 1500
fs = flow_selector(t)
QUERY = query(select.ast("fn")) if fs != None else query(select.ast("fn"))"#,
        ),
        (
            "path_before",
            r#"t = ["x" * 16384] * 1500
pb = path_before(t, "c", "p")
QUERY = query(select.ast("fn").has(pb))"#,
        ),
        (
            "suppress_comments",
            r#"t = ["x" * 16384] * 1500
sup = suppress_comments(t, "d", "e")
QUERY = query(select.ast("fn"), suppress = sup)"#,
        ),
    ];
    for (label, src) in cases {
        let res = load_one(src);
        assert!(
            matches!(&res, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
            "site `{label}` must reject pre-allocation under native allocation budget, got {res:?}"
        );
    }
}

#[test]
fn select_lang_and_suppress_scoped_enforce_budget_after_passing_3_5mb_setup() {
    let setup_ok = load_one(
        r#"
big = "x" * 3500000
e = lower("x" * 16384)
a = tuple_(*([e] * 1160))
l = select.lang("rust")
sup = suppress_scoped("r0")
QUERY = query(l.ast("fn"), suppress = sup) if a != None and len(big) > 0 else query(select.contents())
"#,
    );
    assert!(
        setup_ok.is_ok(),
        "setup constructing 3.5 MB string + 1160-tuple + small lang/suppress must pass under 32 MiB, got {setup_ok:?}"
    );

    let lang_over = load_one(
        r#"
big = "x" * 3500000
e = lower("x" * 16384)
a = tuple_(*([e] * 1160))
l = select.lang(big)
QUERY = query(l.ast("fn")) if a != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&lang_over, Err(BindingError::Evaluation(detail)) if detail.0.contains("query materialization exceeded native allocation budget")),
        "select.lang(3.5MB) after passing setup must fail inside DSL budget check, got {lang_over:?}"
    );

    let suppress_over = load_one(
        r#"
big = "x" * 3500000
e = lower("x" * 16384)
a = tuple_(*([e] * 1160))
sup = suppress_scoped(big)
QUERY = query(select.ast("fn"), suppress = sup) if a != None else query(select.contents())
"#,
    );
    assert!(
        matches!(&suppress_over, Err(BindingError::Evaluation(detail)) if detail.0.contains("query materialization exceeded native allocation budget")),
        "suppress_scoped(3.5MB) after passing setup must fail inside DSL budget check, got {suppress_over:?}"
    );
}

#[test]
fn streamed_path_matches_preserves_exact_sdk_query_and_rejects_vec_doubling_and_near_limit_through()
{
    let loaded = load_one(
        r#"
QUERY = query(select.glob("*.rs", path_matches = [not_(["^foo/", "^bar/"]), "^src/"]))
"#,
    )
    .expect("mixed path_matches glob must load cleanly");
    let expected = Query::from(
        Selector::glob("*.rs")
            .path_excludes("^foo/")
            .path_excludes("^bar/")
            .path_matches("^src/")
            .into_selector()
            .bind(NodeVar::scoped(0_usize.into(), 1_usize.into())),
    );
    assert_eq!(loaded.0.len(), 1_usize);
    assert_eq!(
        loaded.0[0].query, expected,
        "streamed path_matches must preserve exact path_excludes and path_matches order in canonical SDK Query"
    );

    let vec_doubling_bomb = load_one(
        r#"
m = not_(["xxxxxxx"] * 1024)
g = select.glob("*.rs", path_matches = [m] * 1025)
QUERY = query(g)
"#,
    );
    assert!(
        matches!(&vec_doubling_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "path_matches=[m]*1025 crossing 2^20 Vec<RegexPattern> doubling boundary must reject pre-allocation, got {vec_doubling_bomb:?}"
    );

    let near_limit_through_bomb = load_one(
        r#"
t = ["x" * 11133] * 1500
QUERY = query(select.ast("fn").has(parent("ident", through = t)))
"#,
    );
    assert!(
        matches!(&near_limit_through_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "near-limit parent(through=t) must reject in wrapper-specific preflight before allocating WrapperStep vec, got {near_limit_through_bomb:?}"
    );
}

#[test]
fn wrapper_inline_tests_glob_str_options_and_512_vs_513_doubling_enforce_exact_budgets() {
    let single_wrapper_arm_ok = load_one(
        r#"
t = [("fn", None, {"text": ["x"]})] * 3000
b = child("ident", through = t)
s = select.ast("fn").has(b)
QUERY = query([s] * 1)
"#,
    );
    assert!(
        single_wrapper_arm_ok.is_ok(),
        "single arm with 3000 inline-test wrappers must succeed under 32 MiB, got {single_wrapper_arm_ok:?}"
    );

    let repeated_wrapper_arm_bomb = load_one(
        r#"
t = [("fn", None, {"text": ["x"]})] * 3000
b = child("ident", through = t)
s = select.ast("fn").has(b)
QUERY = query([s] * 115)
"#,
    );
    assert!(
        matches!(&repeated_wrapper_arm_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "query([s] * 115) owning 3000 inline-test wrappers must reject early under 32 MiB, got {repeated_wrapper_arm_bomb:?}"
    );

    let glob_str_opts = [
        (
            "path_excludes",
            r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", path_excludes = t)
QUERY = query(select.contents())"#,
        ),
        (
            "path_prefixes",
            r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", path_prefixes = t)
QUERY = query(select.contents())"#,
        ),
        (
            "path_suffixes",
            r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", path_suffixes = t)
QUERY = query(select.contents())"#,
        ),
        (
            "exclude",
            r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", exclude = t)
QUERY = query(select.contents())"#,
        ),
        (
            "module",
            r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", module = t)
QUERY = query(select.contents())"#,
        ),
    ];
    for (opt, src) in glob_str_opts {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
            "glob str option `{opt}` with ['x'*11140]*1500 must reject in preflight, got {rej:?}"
        );
    }

    let geometric_512_ok = load_one(
        r#"
m = not_(["x" * 16] * 1024)
g = select.glob("*.rs", path_matches = [m] * 512)
QUERY = query(select.contents())
"#,
    );
    assert!(
        geometric_512_ok.is_ok(),
        "geometric boundary N=512 (2^19 entries, 24 MiB) must succeed under 32 MiB, got {geometric_512_ok:?}"
    );

    let geometric_513_reject = load_one(
        r#"
m = not_(["x" * 16] * 1024)
g = select.glob("*.rs", path_matches = [m] * 513)
QUERY = query(select.contents())
"#,
    );
    assert!(
        matches!(&geometric_513_reject, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "geometric boundary N=513 (2^20 Vec doubling = 32.03 MiB) must reject early, got {geometric_513_reject:?}"
    );
}

#[test]
fn round13_glob_whole_call_and_branch_wrapper_preflights_enforce_bounds() {
    let mixed_glob_orders = [
        (
            "exclude_then_module",
            r#"
x = "x" * 11140
t = [x] * 1499
g = select.glob("*.rs", exclude = t, module = x)
QUERY = query(select.contents())
"#,
        ),
        (
            "module_then_exclude",
            r#"
x = "x" * 11140
t = [x] * 1499
g = select.glob("*.rs", module = x, exclude = t)
QUERY = query(select.contents())
"#,
        ),
        (
            "matches_then_excludes",
            r#"
m = not_(["x" * 16] * 1024)
g = select.glob("*.rs", path_matches = [m] * 512, path_excludes = "x")
QUERY = query(select.contents())
"#,
        ),
        (
            "excludes_then_matches",
            r#"
m = not_(["x" * 16] * 1024)
g = select.glob("*.rs", path_excludes = "x", path_matches = [m] * 512)
QUERY = query(select.contents())
"#,
        ),
    ];
    for (label, src) in mixed_glob_orders {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
            "{label} must reject in whole-call glob preflight, got {rej:?}"
        );
    }

    let branch_wrapper_bombs = [
        (
            "direct_tuple_seed_boundary",
            r#"
QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 1338]
b = child("ident", through = ("fn", None, {"text": t}))
"#,
        ),
        (
            "list_tuple_seed_boundary",
            r#"
QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 1338]
b = child("ident", through = [("fn", None, {"text": t})])
"#,
        ),
        (
            "direct_tuple_huge_kind_and_dict",
            r#"
QUERY = query(select.contents())
b = child("ident", through = ("x" * 6350000, None, {"text": ["x"] * 30000}))
"#,
        ),
    ];
    for (label, src) in branch_wrapper_bombs {
        let rej = load_one(src);
        assert!(
            matches!(&rej, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
            "{label} must reject in branch/wrapper preflight under 32 MiB, got {rej:?}"
        );
    }

    let small_wrapper_control = load_one(
        r#"
b = child("ident", through = ("fn", None, {"text": ["a", "b"]}))
QUERY = query(select.ast("fn").has(b))
"#,
    );
    assert!(
        small_wrapper_control.is_ok(),
        "small direct tuple wrapper control must succeed, got {small_wrapper_control:?}"
    );
}

#[test]
fn round13_query_arena_and_4096_node_cap_preflight_enforce_bounds() {
    let arena_30000_reject = load_one(
        r#"
s = select.ast("fn").child("*", through = ("fn", None, {"text": ["x"]})).child("*").child("*")
QUERY = query([s] * 30000)
"#,
    );
    assert!(
        matches!(&arena_30000_reject, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "query([s] * 30000) with 4-node selector must reject in whole-query preflight with node cap, got {arena_30000_reject:?}"
    );

    let heavy_under_node_cap_budget_reject = load_one(
        r#"
t = [("fn", None, {"text": ["x"]})] * 300
b = child("ident", through = t)
s = select.ast("fn").has(b)
QUERY = query([s] * 1000)
"#,
    );
    assert!(
        matches!(&heavy_under_node_cap_budget_reject, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "2000-node heavy payload query must reject via native allocation budget before node cap, got {heavy_under_node_cap_budget_reject:?}"
    );

    let distinct_4096_ok =
        load_one(r#"QUERY = query([select.ast("fn", text = str(i)) for i in range(4096)])"#);
    assert!(
        distinct_4096_ok.is_ok(),
        "4,096 distinct selectors must succeed at MAX_LOWER_NODES boundary, got {distinct_4096_ok:?}"
    );
    let distinct_4097_reject =
        load_one(r#"QUERY = query([select.ast("fn", text = str(i)) for i in range(4097)])"#);
    assert!(
        matches!(&distinct_4097_reject, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "4,097 distinct selectors must reject with ERR_LOWER_NODES, got {distinct_4097_reject:?}"
    );

    let repeated_4096_ok = load_one(r#"QUERY = query([select.ast("fn")] * 4096)"#);
    assert!(
        repeated_4096_ok.is_ok(),
        "4,096 repeated selectors must succeed at MAX_LOWER_NODES boundary, got {repeated_4096_ok:?}"
    );
    let repeated_4097_reject = load_one(r#"QUERY = query([select.ast("fn")] * 4097)"#);
    assert!(
        matches!(&repeated_4097_reject, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "4,097 repeated selectors must reject with ERR_LOWER_NODES, got {repeated_4097_reject:?}"
    );

    let unless_4095_ok =
        load_one(r#"QUERY = query(select.ast("fn"), unless = [select.ast("ident")] * 4095)"#);
    assert!(
        unless_4095_ok.is_ok(),
        "1 positive + 4,095 unless selectors (= 4,096 nodes) must succeed, got {unless_4095_ok:?}"
    );
    let unless_4096_reject =
        load_one(r#"QUERY = query(select.ast("fn"), unless = [select.ast("ident")] * 4096)"#);
    assert!(
        matches!(&unless_4096_reject, Err(BindingError::Evaluation(detail)) if detail.0.contains("maximum node budget")),
        "1 positive + 4,096 unless selectors (= 4,097 nodes) must reject with ERR_LOWER_NODES, got {unless_4096_reject:?}"
    );
}
