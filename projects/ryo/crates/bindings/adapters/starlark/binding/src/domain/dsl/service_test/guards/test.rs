//! Guardrail, budget, lint, recursive parameter, and GC proofs for `VmStarlarkRustAdapter`.

use instrumentation::Off;
use ryo::query::select::{Branch, NodeVar, Query, Selector, WrapperStep};
use ryo::query::{Rule, RuleId};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort as _;
use ryo_bindings::binding::types::{
    ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source,
};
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
fn rejects_removed_sql_verbs_relation_trailing_lang_and_cartesian() {
    let sql_join = load_one(
        r#"
a = select.ast("ident")
b = select.ast("ident")
QUERY = query(a.join(b, on = "text"))
"#,
    );
    assert!(matches!(sql_join, Err(BindingError::Evaluation(_))));

    let sql_group = load_one(
        r#"
a = select.ast("ident")
QUERY = query(a.group_by("text").count(gt(1)))
"#,
    );
    assert!(matches!(sql_group, Err(BindingError::Evaluation(_))));

    let removed_relation = load_one(
        r#"
placed = select.relation("placed")
QUERY = query(select.ast("function-declaration").has(placed, on = ("file", "path")))
"#,
    );
    assert!(matches!(removed_relation, Err(BindingError::Evaluation(_))));

    let trailing_lang_after_ast = load_one(r#"QUERY = query(select.ast("ident").lang("rust"))"#);
    assert!(matches!(
        trailing_lang_after_ast,
        Err(BindingError::Evaluation(_))
    ));

    let trailing_lang_after_glob = load_one(r#"QUERY = query(select.glob("*.rs").lang("rust"))"#);
    assert!(matches!(
        trailing_lang_after_glob,
        Err(BindingError::Evaluation(_))
    ));

    let blank_lang = load_one(r#"QUERY = query(select.lang("  ").ast("ident"))"#);
    assert!(matches!(blank_lang, Err(BindingError::Evaluation(_))));

    let cartesian_has = load_one(
        r#"
a = select.ast("ident")
b = select.ast("ident")
QUERY = query(a.has(b))
"#,
    );
    assert!(
        matches!(&cartesian_has, Err(BindingError::Evaluation(detail)) if detail.0.contains("on ="))
    );

    let cartesian_no = load_one(
        r#"
a = select.ast("ident")
b = select.ast("ident")
QUERY = query(a.no(b))
"#,
    );
    assert!(
        matches!(&cartesian_no, Err(BindingError::Evaluation(detail)) if detail.0.contains("on ="))
    );

    let glob_count_no_by = load_one(r#"QUERY = query(select.glob("**/*.rs").count(gt(1)))"#);
    assert!(
        matches!(&glob_count_no_by, Err(BindingError::Evaluation(detail)) if detail.0.contains("by ="))
    );
}

#[test]
fn enforces_vm_tick_heap_callstack_dag_bomb_and_lint_guardrails() {
    let tick_err = load_one(
        r#"
def spin():
    total = 0
    for _ in range(10000):
        for _ in range(100):
            total += 1
    return total

QUERY = query(select.ast("ident", line = spin()))
"#,
    );
    assert!(
        matches!(&tick_err, Err(BindingError::Evaluation(detail)) if detail.0.to_ascii_lowercase().contains("tick"))
    );

    let stack_err = load_one(
        r#"
def dive(n):
    if n <= 0:
        return 1
    return dive(n - 1)

QUERY = query(select.ast("ident", line = dive(200)))
"#,
    );
    assert!(matches!(stack_err, Err(BindingError::Evaluation(_))));

    let heap_err = load_one(
        r#"
def blow():
    buf = "x" * 1024
    for _ in range(20):
        buf = buf + buf
    return buf

QUERY = query(select.ast("ident", text = blow()))
"#,
    );
    assert!(matches!(heap_err, Err(BindingError::Evaluation(_))));

    let dag_err = load_one(
        r#"
def build_bomb():
    b = field("x")
    for _ in range(16):
        b = b.has(b, b)
    return b

QUERY = query(select.ast("root").has(build_bomb()))
"#,
    );
    assert!(matches!(
        &dag_err,
        Err(BindingError::Evaluation(detail) | BindingError::InvalidExport(detail))
            if detail.0.contains("budget")
    ));

    let lint_err = load_one(
        r#"
def helper():
    unused_local = 42
    return "ident"

QUERY = query(select.ast(helper()))
"#,
    );
    assert!(matches!(lint_err, Err(BindingError::Evaluation(_))));
}

#[test]
fn evaluates_shared_libraries_recursive_list_map_params_and_parallel_lpt_pack() {
    let service = crate::factory::new(Off);
    let libraries = BTreeMap::from([
        (
            ScriptFile::from("lib/base.star"),
            Source::from("def base_kind():\n    return \"call-expression\"\n"),
        ),
        (
            ScriptFile::from("lib/helpers.star"),
            Source::from(
                "load(\"lib/base.star\", \"base_kind\")\ndef make_call(names):\n    return select.ast(base_kind()).has(field(\"callee\", text = names))\n",
            ),
        ),
    ]);
    let entries: Vec<ScriptEntry> = (0_usize..10_usize)
        .map(|idx| {
            let pad = "# pad\n".repeat(idx);
            let src = format!(
                "{pad}load(\"lib/helpers.star\", \"make_call\")\nQUERY = query(make_call(params[\"cfg\"][\"targets\"]))\n"
            );
            let mut rule_entry = entry(&format!("pack/r{idx}"), &format!("rules/r{idx}.star"), &src);
            let cfg_map = BTreeMap::from([
                (
                    ParamKey::from("targets"),
                    ParamValue::List(vec![
                        ParamValue::from(format!("fn_{idx}")),
                        ParamValue::from(format!("alt_{idx}")),
                    ]),
                ),
                (ParamKey::from("limit"), ParamValue::from(42_i64)),
                (ParamKey::from("strict"), ParamValue::True),
            ]);
            rule_entry.params = BTreeMap::from([(ParamKey::from("cfg"), ParamValue::Map(cfg_map))]);
            rule_entry
        })
        .collect();
    let rules = service
        .load(Request { entries, libraries })
        .expect("parallel LPT pack with nested List/Map params succeeds");
    assert_eq!(rules.0.len(), 10);
    for (idx, rule) in rules.0.iter().enumerate() {
        assert_eq!(rule.id, RuleId::from(format!("pack/r{idx}")));
        let expected = Query::of(
            Selector::ast("call-expression")
                .bind(var(1))
                .has(Branch::field(
                    "callee",
                    Selector::any()
                        .bind(var(2))
                        .text_in([format!("fn_{idx}"), format!("alt_{idx}")]),
                )),
        );
        assert_eq!(rule.query, expected);
    }

    let mut deep = ParamValue::from(1_i64);
    for _ in 0_usize..40_usize {
        deep = ParamValue::List(vec![deep]);
    }
    let mut deep_entry = entry(
        "pack/deep",
        "rules/deep.star",
        "QUERY = query(select.ast(\"ident\"))\n",
    );
    drop(deep_entry.params.insert(ParamKey::from("nested"), deep));
    let deep_err = service.load(Request {
        entries: vec![deep_entry],
        libraries: BTreeMap::new(),
    });
    assert!(matches!(deep_err, Err(BindingError::ParamBudgetExceeded)));
}

#[test]
fn reports_deterministic_lowest_index_and_cyclic_import_errors() {
    let service = crate::factory::new(Off);
    let err_pack = service.load(Request {
        entries: vec![
            entry(
                "pack/ok",
                "rules/ok.star",
                r#"QUERY = query(select.ast("ident"))"#,
            ),
            entry("pack/fail_1", "rules/fail1.star", "X = 1\n"),
            entry("pack/fail_2", "rules/fail2.star", "Y = 2\n"),
        ],
        libraries: BTreeMap::new(),
    });
    assert!(
        matches!(&err_pack, Err(BindingError::InvalidExport(detail)) if detail.0.contains("rules/fail1.star"))
    );
    let cyclic_err = service.load(Request {
        entries: vec![entry(
            "pack/c",
            "rules/c.star",
            "load(\"a.star\", \"A\")\nQUERY = query(select.ast(A))\n",
        )],
        libraries: BTreeMap::from([
            (
                ScriptFile::from("a.star"),
                Source::from("load(\"b.star\", \"B\")\nA = B\n"),
            ),
            (
                ScriptFile::from("b.star"),
                Source::from("load(\"a.star\", \"A\")\nB = A\n"),
            ),
        ]),
    });
    assert_eq!(cyclic_err, Err(BindingError::CyclicImport));
}

#[test]
fn builds_through_wrapper_list_large_tuple_table_and_nested_line_branches() {
    let through_rule = load_one(
        r#"
QUERY = query(
    select.ast("call").field(
        "callee",
        through = [("paren", "expr", {"text": "x"}), ("cast", None)],
    )
)
"#,
    )
    .expect("through_any builds");
    assert_eq!(
        through_rule.query,
        Query::of(
            Selector::ast("call")
                .bind(var(1))
                .field("callee")
                .with_through_any([
                    WrapperStep::field("paren", "expr").text("x"),
                    WrapperStep::kind("cast"),
                ])
                .bind(var(2))
        )
    );

    let line_rule = load_one(
        r#"
QUERY = query(
    select.line(inside = "comment", starts_with = "//", line_head = True)
        .has(prev(text = "").has(prev(text = "")))
)
"#,
    )
    .expect("nested line branch builds");
    assert_eq!(
        line_rule.query,
        Query::of(
            Selector::line_inside(["comment"])
                .bind(var(1))
                .starts_with("//")
                .line_head()
                .has(
                    Branch::prev(Selector::any().bind(var(2)).text(""))
                        .has(Branch::prev(Selector::any().bind(var(3)).text("")))
                )
        )
    );

    let big_table = load_one(
        r#"
BIG_PAIRS = [("m" + str(i), "f" + str(i)) for i in range(2000)]
call = select.ast("call")
obj = field("object")
attr = field("attr")
QUERY = query(
    call.has(
        obj,
        attr,
        tuple_(obj.static_name, attr.static_name).is_(BIG_PAIRS),
        tuple_(obj.static_name, attr.static_name).is_(not_(BIG_PAIRS)),
    )
)
"#,
    );
    let big_rule = big_table.expect("2000-row tuple table must unpack cleanly");
    assert_eq!(big_rule.id, RuleId::from("test/rule"));
}

#[test]
fn rejects_cyclic_containers_native_memory_bombs_and_bad_dir_filters() {
    let cyclic_list = load_one("a = []\na.append(a)\nQUERY = query(select.ast(a))\n");
    assert!(
        matches!(&cyclic_list, Err(BindingError::Evaluation(detail)) if detail.0.contains("budget"))
    );

    let cyclic_dict = load_one(
        r#"
d = {}
d["k"] = d
QUERY = query(select.ast("ident", x = d))
"#,
    );
    assert!(
        matches!(&cyclic_dict, Err(BindingError::Evaluation(detail)) if detail.0.contains("budget"))
    );

    let mem_bomb = load_one(
        r#"
s = "x" * 16384
items = [s] * 4000
QUERY = query(select.ast("ident", text = items))
"#,
    );
    assert!(
        matches!(&mem_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget"))
    );

    let bad_dir = load_one(r#"QUERY = query(select.glob("pkg/", executable = True).has("a.py"))"#);
    assert!(matches!(bad_dir, Err(BindingError::Evaluation(_))));
}

#[test]
fn isolates_per_rule_params_and_survives_starlark_gc_across_rules() {
    let service = crate::factory::new(Off);
    let make_params = || {
        (0_usize..8).map(|i| {
            let mut rule_entry = entry(
                &format!("p/r{i}"), &format!("r/p{i}.star"),
                "if \"leaked\" in params:\n    fail(\"leaked\")\nk = params[\"k\"]\nparams[\"k\"] = \"x\"\nparams[\"leaked\"] = \"y\"\nQUERY = query(select.ast(\"ident\", text = k))\n",
            );
            drop(
                rule_entry
                    .params
                    .insert(ParamKey::from("k"), ParamValue::from(format!("v{i}"))),
            );
            rule_entry
        }).collect()
    };
    let rules_a = service
        .load(Request {
            entries: make_params(),
            libraries: BTreeMap::new(),
        })
        .expect("a");
    let rules_b = service
        .load(Request {
            entries: make_params(),
            libraries: BTreeMap::new(),
        })
        .expect("b");
    assert_eq!(rules_a, rules_b);
    for (i, rule) in rules_a.0.iter().enumerate() {
        assert_eq!(
            rule.query,
            Query::of(
                Selector::ast("ident")
                    .bind(var(1))
                    .text(format!("v{i}").as_str())
            )
        );
    }

    let gc_entries: Vec<ScriptEntry> = (0_usize..48_usize)
        .map(|idx| {
            let src = format!(
                r#"
ITEMS = ["sym_" + str(i) + "_{idx}" for i in range(400)]
QUERY = query(select.ast("identifier", text = ITEMS))
"#
            );
            entry(
                &format!("gc/r{idx:02}"),
                &format!("rules/gc_{idx:02}.star"),
                &src,
            )
        })
        .collect();
    let gc_rules = service
        .load(Request {
            entries: gc_entries,
            libraries: BTreeMap::new(),
        })
        .expect("48 GC-triggering rules must succeed");
    assert_eq!(gc_rules.0.len(), 48);
    assert_eq!(gc_rules.0[0].id, RuleId::from("gc/r00"));
    assert_eq!(gc_rules.0[47].id, RuleId::from("gc/r47"));
}

#[test]
fn arithmetic_shares_native_allocation_budget_across_add_radd_and_sub() {
    let add_bomb = load_one(
        r#"
def _build():
    s = select.ast("ident")
    e = s.text
    big = "x" * 16384
    items = [e + big for _ in range(2500)]
    return query(s) if len(items) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&add_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "expected native allocation budget exhaustion on `+`, got {add_bomb:?}"
    );

    let radd_bomb = load_one(
        r#"
def _build():
    s = select.ast("ident")
    e = s.text
    big = "x" * 16384
    items = [big + e for _ in range(2500)]
    return query(s) if len(items) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&radd_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "expected native allocation budget exhaustion on `radd`, got {radd_bomb:?}"
    );

    let sub_bomb = load_one(
        r#"
def _build():
    s = select.ast("ident")
    e = s.field_index
    big = "x" * 16384
    items = [e - big for _ in range(2500)]
    return query(s) if len(items) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&sub_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "expected native allocation budget exhaustion on `-`, got {sub_bomb:?}"
    );
}

#[test]
fn rejects_misspelled_kwargs_on_query_and_builders() {
    let cases = [
        r#"s = select.ast("ident"); QUERY = query(s, unless_extra = s)"#,
        r#"s = select.ast("ident"); QUERY = query(s, suppress_extra = None)"#,
        r#"s = select.ast("ident"); QUERY = query(s.emit(s, var_extra = s))"#,
        r#"s = select.ast("ident"); QUERY = query(s.span(s, s, end_extra = s))"#,
        r#"s = select.ast("ident"); QUERY = query(s.keyed(s, key_extra = s))"#,
        r#"s = select.ast("ident"); QUERY = query(s.count(child("ident"), 1, extra = 1))"#,
        r#"s = select.ast("ident"); QUERY = query(s.suppress(None, extra = 1))"#,
        r#"s = select.ast("ident"); QUERY = query(s, suppress = suppress_scoped("x", scope_extra = s))"#,
        r#"QUERY = query(select.ast("ident").has(flow_selector("call", extra = 1)))"#,
        r#"QUERY = query(select.ast("ident", unknown_kwarg = "x"))"#,
        r#"QUERY = query(select.glob("*.rs", exclude_extra = None))"#,
    ];
    for src in cases {
        let outcome = load_one(src);
        assert!(
            matches!(outcome, Err(BindingError::Evaluation(_))),
            "misspelled kwarg must fail loudly for: {src} (got {outcome:?})"
        );
    }
}

#[test]
fn frozen_library_values_isolate_native_budget_across_parallel_entries() {
    let service = crate::factory::new(Off);
    let mut libraries = BTreeMap::new();
    drop(libraries.insert(
        ScriptFile::from("lib/shared.star"),
        Source::from(r#"LIB_EXPR = select.ast("ident").text"#),
    ));
    let entries: Vec<ScriptEntry> = (0_usize..32_usize)
        .map(|idx| {
            let src = r#"
load("lib/shared.star", "LIB_EXPR")

def _build():
    big = "x" * 16384
    items = [LIB_EXPR + big for _ in range(128)]
    return query(select.ast("ident")) if len(items) > 0 else query(select.ast("ident"))

QUERY = _build()
"#;
            entry(
                &format!("iso/r{idx:02}"),
                &format!("rules/iso_{idx:02}.star"),
                src,
            )
        })
        .collect();
    let loaded = service
        .load(Request {
            entries,
            libraries: libraries.clone(),
        })
        .expect("32 parallel entries spending ~2 MiB each (~64 MiB total) on frozen LIB_EXPR must all succeed");
    assert_eq!(loaded.0.len(), 32_usize);

    let single_over = service.load(Request {
        entries: vec![entry(
            "iso/over",
            "rules/iso_over.star",
            r#"
load("lib/shared.star", "LIB_EXPR")

def _build():
    big = "x" * 16384
    items = [LIB_EXPR + big for _ in range(2500)]
    return query(select.ast("ident")) if len(items) > 0 else query(select.ast("ident"))

QUERY = _build()
"#,
        )],
        libraries,
    });
    assert!(
        matches!(&single_over, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "single entry exceeding 32 MiB on frozen LIB_EXPR must fail, got {single_over:?}"
    );
}

#[test]
fn query_materialization_enforces_pre_construction_native_budget() {
    let arms_bomb = load_one(
        r#"
big = "x" * 16384
s = select.ast("ident", text = big)
QUERY = query([s] * 2500)
"#,
    );
    assert!(
        matches!(&arms_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "repeated large-text arms in query(...) must fail before exceeding 32 MiB, got {arms_bomb:?}"
    );

    let unless_bomb = load_one(
        r#"
big = "x" * 16384
s = select.ast("ident", text = big)
QUERY = query(select.ast("ident"), unless = [s] * 2500)
"#,
    );
    assert!(
        matches!(&unless_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "repeated large-text unless selectors must fail before exceeding 32 MiB, got {unless_bomb:?}"
    );
}

#[test]
fn get_attr_enforces_native_budget_ceiling() {
    // Both halves stay comfortably under 32 MiB independently.
    let arith_only = load_one(
        r#"
def _build():
    s = select.ast("ident")
    e = s.text
    big = "x" * 16384
    items = [e + big for _ in range(900)]
    return query(s) if len(items) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        arith_only.is_ok(),
        "local arithmetic half alone under 32 MiB must pass, got {arith_only:?}"
    );
    let attrs_only = load_one(
        r#"
def _build():
    s = select.ast("ident")
    attrs = [s.text for _ in range(60000)]
    return query(s) if len(attrs) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        attrs_only.is_ok(),
        "local get_attr half alone under 32 MiB must pass, got {attrs_only:?}"
    );
    let attr_bomb = load_one(
        r#"
def _build():
    s = select.ast("ident")
    e = s.text
    big = "x" * 16384
    items = [e + big for _ in range(900)]
    attrs = [s.text for _ in range(60000)]
    return query(s) if len(items) + len(attrs) > 0 else query(s)

QUERY = _build()
"#,
    );
    assert!(
        matches!(&attr_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "combined local arith + get_attr crossing 32 MiB must abort with budget error, got {attr_bomb:?}"
    );
}

#[test]
fn with_fields_and_large_ast_kind_enforce_pre_materialization_budget() {
    let field_bomb = load_one(
        r#"
s = select.ast("ident").with_fields(k = "x" * 16384)
QUERY = query([s] * 2500)
"#,
    );
    assert!(
        matches!(&field_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "with_fields literal bomb in query(...) must fail before exceeding 32 MiB, got {field_bomb:?}"
    );

    let kind_bomb = load_one(
        r#"
s = select.ast("x" * 16384)
QUERY = query([s] * 2500)
"#,
    );
    assert!(
        matches!(&kind_bomb, Err(BindingError::Evaluation(detail)) if detail.0.contains("native allocation budget")),
        "large AST kind bomb in query(...) must fail before exceeding 32 MiB, got {kind_bomb:?}"
    );
}
