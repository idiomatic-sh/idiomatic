use super::{Program, json};
use serde_json::json;
use std::path::Path;

#[test]
fn ordered_siblings() {
    let spec = json!([{"name":"repeat","keys":["repeat"],"directive":"^ignore","entry":"x","clauses":[{
        "nodes":[{"kinds":["member"],"slot":1,"edges":[1,2]},{"via":{"Field":"name"},"kinds":["string"],"slot":0},{"via":"After","kinds":["member"],"slot":2,"key":[1,2,"StaticName"]}]
    }]}]);
    let program =
        Program::compile(serde_json::to_vec(&spec).unwrap().as_slice(), json::kind).unwrap();
    json::validate(&program).unwrap();
    let mut output = Vec::new();
    let doc = br#"{"x":{"x":1},"\u0078":2}"#;
    json::run(&program, Path::new("a.json"), &doc[..], &mut output).unwrap();
    let row: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(
        &doc[row["start"].as_u64().unwrap() as usize..row["end"].as_u64().unwrap() as usize],
        br#""\u0078""#
    );
    output.clear();
    let bad = [doc.as_slice(), b"{}"].concat();
    assert!(json::run(&program, Path::new("a.json"), bad.as_slice(), &mut output).is_err());
    assert!(output.is_empty());
}

#[test]
fn reject_mismatched_fact_types_before_opening_inputs() {
    let spec = json!([{"name":"limit","keys":["limit"],"directive":"^ignore","entry":"x","clauses":[{
        "nodes":[{"kinds":["number"],"slot":0,"tests":[{"property":"NumericValue","op":"Equal","rhs":{"Text":"1"}}]}]
    }]}]);
    let program =
        Program::compile(serde_json::to_vec(&spec).unwrap().as_slice(), json::kind).unwrap();
    assert!(json::validate(&program).is_err());
}

#[test]
fn ordering_only_compares_the_previous_name_in_the_same_scope() {
    let spec = json!([{"name":"order","keys":["order"],"directive":"^ignore","entry":"x","clauses":[{
        "nodes":[{"kinds":["member"],"slot":1,"edges":[1,2]},{"via":{"Field":"name"},"kinds":["string"],"slot":0},{"via":"After","seal":"Last","kinds":["member"],"slot":2}],"conditions":[{"slot":1,"property":"StaticName","op":"Less","rhs":{"Read":[2,"StaticName"]}}]
    }]}]);
    let program =
        Program::compile(serde_json::to_vec(&spec).unwrap().as_slice(), json::kind).unwrap();
    json::validate(&program).unwrap();
    let doc = r#"[{"z":{"a":0},"m":1,"m":2,"n":3},{"a":0}]"#;
    let mut output = Vec::new();
    json::run(&program, Path::new("a.json"), doc.as_bytes(), &mut output).unwrap();
    let row: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let start = doc.find(r#""m""#).unwrap();
    assert_eq!(
        row,
        json!({"rule":"order","file":"a.json","start":start,"end":start+3})
    );
}

#[test]
fn sibling_slots_reset_after_rehash_and_scope_close() {
    let spec = json!([{"name":"repeat","keys":["repeat"],"directive":"^ignore","entry":"x","clauses":[{
        "nodes":[{"kinds":["member"],"slot":1,"edges":[1,2]},{"via":{"Field":"name"},"kinds":["string"],"slot":0},{"via":"After","kinds":["member"],"slot":2,"key":[1,2,"StaticName"]}]
    }]}]);
    let program =
        Program::compile(serde_json::to_vec(&spec).unwrap().as_slice(), json::kind).unwrap();
    json::validate(&program).unwrap();
    let keys = (0..2048)
        .map(|n| format!(r#""k{n}":0"#))
        .collect::<Vec<_>>()
        .join(",");
    let doc = format!(r#"[{{"":0,{keys},"":1,"k2047":2}},{{"":0,"k2047":1,"k1":2}}]"#);
    let mut output = Vec::new();
    json::run(&program, Path::new("a.json"), doc.as_bytes(), &mut output).unwrap();
    let actual = serde_json::Deserializer::from_slice(&output)
        .into_iter::<serde_json::Value>()
        .map(|row| {
            let row = row.unwrap();
            &doc[row["start"].as_u64().unwrap() as usize..row["end"].as_u64().unwrap() as usize]
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, [r#""""#, r#""k2047""#]);
}

/// Check the complete publication for one numeric rule, including its original byte span.
fn check_suppression(doc: &str, expected: Option<usize>) {
    let spec = json!([{
        "name":"no-unsafe-values", "keys":["no-unsafe-values"],
        "directive":r"(?s)^\s*eslint-(?:(?P<same>disable-line)|(?P<next>disable-next-line)|(?P<disable>disable)|(?P<enable>enable))(?:\s+(?P<list>.*?))?(?:--.*)?$",
        "entry":r"(?:^|,)\s*(?:[^,\s]*/)?(?P<name>[^,\s]+)\s*",
        "clauses":[{
            "nodes":[{"kinds":["number"],"slot":0,"tests":[{"property":"NumericValue","op":"Greater","rhs":{"Number":9007199254740991_i64}}]}]
        }]
    }]);
    let program =
        Program::compile(serde_json::to_vec(&spec).unwrap().as_slice(), json::kind).unwrap();
    json::validate(&program).unwrap();
    let mut output = Vec::new();
    json::run(&program, Path::new("a.jsonc"), doc.as_bytes(), &mut output).unwrap();
    if let Some(start) = expected {
        let row: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(
            row,
            json!({"rule":"no-unsafe-values","file":"a.jsonc","start":start,"end":start+16})
        );
    } else {
        assert!(output.is_empty(), "{doc}");
    }
}

#[test]
fn trailing_next_directive_governs_its_own_line() {
    check_suppression(
        "[9007199254740992, // eslint-disable-next-line no-unsafe-values\n1]",
        None,
    );
    check_suppression(
        "[\n9007199254740992 // eslint-disable-next-line no-unsafe-values\n]",
        None,
    );
}

#[test]
fn next_line_starts_after_a_block_comment_closes() {
    for doc in [
        "[\n/* eslint-disable-next-line no-unsafe-values\n */\n9007199254740992,\n9007199254740992\n]",
        "[\n/*\n eslint-disable-next-line no-unsafe-values */\n9007199254740992,\n9007199254740992\n]",
        "[\n9007199254740992, /* eslint-disable-next-line no-unsafe-values\n*/\n9007199254740992\n]",
    ] {
        check_suppression(doc, Some(doc.rfind("9007199254740992").unwrap()));
    }
}

#[test]
fn line_suppression_ends_after_the_matching_bracket_line() {
    check_suppression(
        "// eslint-disable-next-line no-unsafe-values\n[\n9007199254740992\n]",
        None,
    );
    let doc = "[\n// eslint-disable-next-line no-unsafe-values\n[[\n9007199254740992\n],\n9007199254740992\n],\n9007199254740992\n]";
    check_suppression(doc, Some(doc.rfind("9007199254740992").unwrap()));
}

#[test]
fn persistent_disable_requires_a_standalone_comment() {
    let doc = "[0, /* eslint-disable no-unsafe-values */ 9007199254740992]";
    check_suppression(doc, Some(doc.find("9007199254740992").unwrap()));
    check_suppression(
        "// eslint-disable no-unsafe-values\n[9007199254740992]",
        None,
    );
}

/// Exercise spilling, multi-page merges, duplicate rows and both decimal
/// delimiters against a byte sort of independently serialized findings.
#[test]
fn canonical_order_survives_spills_and_worker_interleaving() {
    use super::ordered::{Batch, Runs};
    use std::sync::Mutex;
    use stream_proof::interface::Span;
    use stream_proof::outbound::findings::adapters::journal::Records;
    let runs = Mutex::new(Runs::new());
    let mut expected = Vec::new();
    for path in [r#""z.json""#, r#""a\".json""#] {
        let mut batch = Batch::new(&runs);
        for i in 0..70001 {
            let (id, label) = if i % 5 == 0 {
                (1, r#""a""#)
            } else {
                (0, r#""b""#)
            };
            let start = [0, 1, 10, 12, 123, 1234, u64::MAX][i % 7];
            let end = if i % 2 == 0 {
                u64::MAX
            } else {
                start.saturating_mul(10)
            };
            (&mut batch)
                .emit(id, label, path, Span { start, end })
                .unwrap();
            expected.push(format!(
                r#"{{"rule":{label},"file":{path},"start":{start},"end":{end}}}"#
            ));
        }
        batch.flush().unwrap();
    }
    let mut actual = Vec::new();
    runs.into_inner().unwrap().publish(&mut actual).unwrap();
    expected.sort_unstable();
    assert_eq!(
        actual.iter().filter(|&&b| b == b'\n').count(),
        expected.len()
    );
    assert!(std::str::from_utf8(&actual).unwrap().lines().eq(expected));
}

#[test]
fn spilled_names_preserve_equality_order_and_scope() {
    use super::names::History;
    use std::cmp::Ordering::{Equal, Greater, Less};
    let hash = hashbrown::DefaultHashBuilder::default();
    let mut names = History::default();
    let long = "ø".repeat(150_000);
    let later = "λ".repeat(150_000);
    for (key, seen, order) in [
        ("", false, None),
        ("a", false, Some(Greater)),
        (long.as_str(), false, Some(Greater)),
        ("b", false, Some(Less)),
        ("a", true, Some(Less)),
        ("a", true, Some(Equal)),
        (later.as_str(), false, Some(Greater)),
        ("b", true, Some(Less)),
        (long.as_str(), true, Some(Greater)),
        (later.as_str(), true, Some(Greater)),
        ("", true, Some(Less)),
    ] {
        assert_eq!(names.advance(key, true, &hash).unwrap(), (seen, order));
    }
    names.close();
    assert_eq!(names.advance("a", true, &hash).unwrap(), (false, None));
}

#[test]
fn positive_equality_is_never_reinterpreted_as_an_exclusion() {
    let spec = json!([{"name":"compare","clauses":[{"nodes":[
        {"kinds":["member"],"edges":[1,2]},
        {"via":{"Field":"name"},"kinds":["string"],"slot":0},
        {"via":{"Field":"value"},"kinds":["string"],"tests":[
            {"property":"StaticName","op":"Equal","rhs":{"Read":[0,"StaticName"]}}
        ]}
    ]}]}]);
    let bytes = serde_json::to_vec(&spec).unwrap();
    assert!(Program::compile(bytes.as_slice(), json::kind).is_err());
}

#[test]
fn cycles_and_multiple_owners_fail_before_scanning() {
    for edges in [vec![1, 1], vec![0, 1], vec![2], vec![]] {
        let spec = json!([{"name":"invalid","clauses":[{"nodes":[
            {"kinds":["object"],"edges":edges},
            {"via":"Child","kinds":["member"],"slot":0}
        ]}]}]);
        let bytes = serde_json::to_vec(&spec).unwrap();
        assert!(Program::compile(bytes.as_slice(), json::kind).is_err());
    }
}

#[test]
fn stable_ids_cross_spills_and_reset_at_scope_end() {
    let hash = hashbrown::DefaultHashBuilder::default();
    let mut names = super::names::History::default();
    let first = names.intern("a", &hash).unwrap();
    let mark = names.watermark();
    let large = "x".repeat(300_000);
    let other = names.intern(&large, &hash).unwrap();
    names.intern("b", &hash).unwrap();
    assert!(first < mark && other >= mark);
    assert_eq!(first, names.intern("a", &hash).unwrap());
    assert_eq!(other, names.intern(&large, &hash).unwrap());
    names.close();
    assert_eq!(names.watermark(), 0);
}

#[test]
fn a_nested_disable_can_outlive_its_inner_enable() {
    let doc = concat!(
        "// eslint-disable no-unsafe-values\n",
        "// eslint-disable no-unsafe-values\n",
        "// eslint-enable no-unsafe-values\n",
        "[9007199254740992]"
    );
    check_suppression(doc, None);
    let doc = "[\n  // eslint-disable no-unsafe-values\n  9007199254740992,\n9007199254740992\n]";
    check_suppression(doc, Some(59));
}

#[test]
fn inline_disable_waits_for_the_next_physical_code_line() {
    let doc = "[\n    0,\n  /* eslint-disable no-unsafe-values */ 9007199254740992,\n    0\n]";
    check_suppression(doc, Some(doc.find("9007199254740992").unwrap()));
    check_suppression(
        "// eslint-disable-next-line no-unsafe-values\r[9007199254740992]",
        None,
    );
}
