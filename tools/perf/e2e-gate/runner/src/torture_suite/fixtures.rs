//! Inputs for full-size and paired linearity probes.
use super::scaled;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub(super) fn write_fixture(root: &Path, rel: &str, content: &str) -> Result<(), String> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create {}: {err}", parent.display()))?;
    }
    fs::write(&path, content).map_err(|err| format!("failed to write {}: {err}", path.display()))
}

fn gen_json_wide_members(n: usize) -> String {
    let mut out = String::with_capacity(n * 68 + 160);
    out.push_str(
        "{\n  \"openapi\": \"3.0.3\",\n  \"info\": {\"title\": \"Wide\", \"version\": \"1.0\"},\n  \"paths\": {},\n  \"components\": {\"schemas\": {\n",
    );
    for i in 0..n {
        if i > 0 {
            out.push_str(",\n");
        }
        let _ = write!(
            &mut out,
            "  \"prop_{i}\": {{\"type\": \"string\", \"description\": \"val {i}\"}}"
        );
    }
    out.push_str("\n  }}\n}\n");
    out
}

// Fixed-width keys prevent the lexical inversion at key10 after key9.
// A probe looking for an earlier, greater key must exhaust each prefix.
fn gen_yaml_sorted_mapping(n: usize) -> String {
    sorted_mapping(n, "0")
}

// Each adjacent key visits more inner parents than the sibling index has slots.
fn gen_yaml_sorted_nested(n: usize) -> String {
    sorted_mapping(n, &format!("[{}]", ["{a: 1, b: 2}"; 10].join(", ")))
}

fn sorted_mapping(n: usize, value: &str) -> String {
    let mut out = String::with_capacity(n * (value.len() + 16));
    let width = n.to_string().len();
    for i in 0..n {
        let _ = writeln!(&mut out, "key{i:0width$}: {value}");
    }
    out
}

// Grow declarations, hits and misses together. Repeated scans of one side
// stay invisible when the other side has a fixed size.
fn gen_json_reference_lookups(n: usize) -> String {
    let mut out = String::from(r#"{"openapi":"3.0.3","tags":["#);
    for i in 0..n {
        if i != 0 {
            out.push(',');
        }
        let _ = write!(&mut out, r#"{{"name":"known{i}"}}"#);
    }
    out.push_str(r#"],"paths":{"#);
    for i in 0..n {
        if i != 0 {
            out.push(',');
        }
        let _ = write!(
            &mut out,
            r#""/p{i}":{{"get":{{"operationId":"op{i}","tags":["known{i}","missingTag{i}"],"security":[{{"auth{i}":[],"missingLocal{i}":[]}}]}}}}"#
        );
    }
    out.push_str(r#"},"components":{"links":{"#);
    for i in 0..n {
        if i != 0 {
            out.push(',');
        }
        let _ = write!(
            &mut out,
            r#""valid{i}":{{"operationId":"op{i}"}},"other{i}":{{"operationId":"missingOp{i}"}}"#
        );
    }
    out.push_str(r#"},"securitySchemes":{"#);
    for i in 0..n {
        if i != 0 {
            out.push(',');
        }
        let _ = write!(&mut out, r#""auth{i}":{{"type":"http","scheme":"basic"}}"#);
    }
    out.push_str(r#"}},"security":["#);
    for i in 0..n {
        if i != 0 {
            out.push(',');
        }
        let _ = write!(&mut out, r#"{{"auth{i}":[],"missingAuth{i}":[]}}"#);
    }
    out.push_str("]}");
    out
}

fn gen_yaml_reference_lookups(n: usize) -> String {
    let mut out = String::from("openapi: 3.0.3\ntags:\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "  - name: known{i}");
    }
    out.push_str("paths:\n");
    for i in 0..n {
        let _ = writeln!(
            &mut out,
            "  /p{i}:\n    get:\n      operationId: op{i}\n      tags: [known{i}, missingTag{i}]\n      security: [{{auth{i}: [], missingLocal{i}: []}}]"
        );
    }
    out.push_str("components:\n  links:\n");
    for i in 0..n {
        let _ = writeln!(
            &mut out,
            "    valid{i}: {{operationId: op{i}}}\n    other{i}: {{operationId: missingOp{i}}}"
        );
    }
    out.push_str("  securitySchemes:\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "    auth{i}: {{type: http, scheme: basic}}");
    }
    out.push_str("security:\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "  - {{auth{i}: [], missingAuth{i}: []}}");
    }
    out
}

fn gen_json_swagger_lookups(n: usize) -> String {
    let mut defs = String::new();
    let mut local = String::new();
    let mut global = String::new();
    for i in 0..n {
        let sep = if i == 0 { "" } else { "," };
        let _ = write!(&mut defs, r#"{sep}"auth{i}":{{"type":"basic"}}"#);
        let _ = write!(&mut local, r#"{sep}{{"auth{i}":[],"missingLocal{i}":[]}}"#);
        let _ = write!(&mut global, r#"{sep}{{"auth{i}":[],"missingAuth{i}":[]}}"#);
    }
    format!(
        r#"{{"swagger":"2.0","securityDefinitions":{{{defs}}},"security":[{global}],"paths":{{"/p":{{"get":{{"security":[{local}]}}}}}}}}"#
    )
}

fn gen_yaml_swagger_lookups(n: usize) -> String {
    let mut out = String::from("swagger: '2.0'\nsecurityDefinitions:\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "  auth{i}: {{type: basic}}");
    }
    out.push_str("security: [");
    for i in 0..n {
        if i != 0 {
            out.push(',');
        }
        let _ = write!(&mut out, "{{auth{i}: [], missingAuth{i}: []}}");
    }
    out.push_str("]\npaths:\n  /p:\n    get:\n      security:\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "        - {{auth{i}: [], missingLocal{i}: []}}");
    }
    out
}

const SWAGGER: [(&str, &str); 2] = [
    ("oas2-operation-security-defined", "missingAuth"),
    ("oas2-operation-security-defined", "missingLocal"),
];

pub(super) const REFERENCES: [(&str, &str); 4] = [
    ("oas3-operation-security-defined", "missingLocal"),
    ("operation-tag-defined", "missingTag"),
    ("oas3-document-relationships", "missingOp"),
    ("oas3-operation-security-defined", "missingAuth"),
];

/// Verify every missing key by rule and exact byte range, including JSON
/// quotes. Extra findings for resolved names and duplicates also fail.
pub(super) fn verify_references(
    input: &str,
    dump: impl std::io::BufRead,
    references: &[(&str, &str)],
    n: usize,
) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    struct Finding<'a> {
        rule: &'a str,
        start: usize,
        end: usize,
    }
    let quoted = usize::from(input.starts_with('{'));
    let mut expected = references
        .iter()
        .flat_map(|&(rule, key)| {
            input.match_indices(key).map(move |(offset, _)| {
                let digits = input[offset + key.len()..]
                    .bytes()
                    .take_while(u8::is_ascii_digit)
                    .count();
                (rule, offset - quoted, offset + key.len() + digits + quoted)
            })
        })
        .collect::<std::collections::BTreeSet<_>>();
    if expected.len() != n * references.len() {
        return Err(format!(
            "invalid reference fixture, found {} missing keys for n={n}",
            expected.len()
        ));
    }
    for line in dump.lines() {
        let line = line.map_err(|error| error.to_string())?;
        let hit: Finding<'_> = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if let Some(&(name, _)) = references.iter().find(|&&(name, _)| name == hit.rule)
            && !expected.remove(&(name, hit.start, hit.end))
        {
            return Err(format!("unexpected reference finding: {line}"));
        }
    }
    if let Some(missing) = expected.first() {
        return Err(format!(
            "missing reference finding {missing:?} ({} total missing)",
            expected.len()
        ));
    }
    Ok(())
}

fn gen_yaml_wide_schemas(n: usize) -> String {
    let mut out = String::with_capacity(n * 64 + 128);
    out.push_str(
        "openapi: 3.0.3\ninfo:\n  title: Wide\n  version: '1.0'\npaths: {}\ncomponents:\n  schemas:\n",
    );
    for i in 0..n {
        let _ = writeln!(
            &mut out,
            "    Schema{i}:\n      type: object\n      description: desc {i}"
        );
    }
    out
}

fn gen_yaml_swagger2_schemas(n: usize) -> String {
    let mut out = String::with_capacity(n * 60 + 128);
    out.push_str(
        "swagger: \"2.0\"\ninfo:\n  title: WideSwagger2\n  version: '1.0'\npaths: {}\ndefinitions:\n",
    );
    for i in 0..n {
        let _ = writeln!(
            &mut out,
            "  Schema{i}:\n    type: object\n    description: desc {i}"
        );
    }
    out
}

fn gen_py_wide_dict(n: usize) -> String {
    let mut out = String::with_capacity(n * 24 + 16);
    out.push_str("D = {\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "    \"k{i}\": {i},");
    }
    out.push_str("}\n");
    out
}

fn gen_py_tuple_dict(n: usize) -> String {
    let mut out = String::with_capacity(n * 36 + 16);
    out.push_str("META = {\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "    ({i}, {}): ({}, {}),", i + 1, i + 1, i + 2);
    }
    out.push_str("}\n");
    out
}

pub(super) fn gen_ts_wide_obj(n: usize) -> String {
    let fn_count = (n / 4).max(1);
    let mut out = String::with_capacity(n * 24 + fn_count * 96 + 64);
    out.push_str("export const BIG = {\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "  k{i}: {i},");
    }
    out.push_str("};\n");
    for i in 0..fn_count {
        if i % 16 == 0 {
            // Exercises void-path flow analysis (`function-declaration` with `flow_path = void()`).
            let _ = writeln!(
                &mut out,
                "export function fn_{i}(c: number) {{ if (c === {i}) {{ return {i}; }} }}"
            );
        } else if i % 16 == 1 {
            // Exercises unreachable return flow analysis (`return-statement` with `flow_reachable = 0`).
            let _ = writeln!(
                &mut out,
                "export function fn_{i}(c: number): number {{ return c + {i}; return {i}; }}"
            );
        } else {
            let _ = writeln!(
                &mut out,
                "export function fn_{i}(c: number): number {{ if (c === {i}) {{ return {i}; }} return c + 1; }}"
            );
        }
    }
    out
}

fn gen_go_wide_var(n: usize) -> String {
    let mut out = String::with_capacity(n * 40 + 48);
    out.push_str("package p\n\nimport \"fmt\"\n\nvar (\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "    v{i} = fmt.Sprintf(\"%d\", {i})");
    }
    out.push_str(")\n");
    out
}

fn gen_html_wide_elements(n: usize) -> String {
    let pairs = (n / 2).max(1);
    let mut out = String::with_capacity(pairs * 72 + 96);
    out.push_str("<!DOCTYPE html><html lang=\"en\"><head><title>T</title></head><body>\n");
    for i in 0..pairs {
        let _ = writeln!(
            &mut out,
            "<div class=\"c{}\" data-id=\"{i}\"><span>item {i}</span></div>",
            i % 16
        );
    }
    out.push_str("</body></html>\n");
    out
}

fn gen_css_wide_decls(n: usize) -> String {
    let rules = (n / 4).max(1);
    let mut out = String::with_capacity(rules * 84);
    for i in 0..rules {
        let _ = writeln!(
            &mut out,
            ".cls-{i} {{ color: #123456; margin: 4px 8px; padding: 2px; display: flex; }}"
        );
    }
    out
}

fn gen_md_links(n: usize) -> String {
    let mut s = String::with_capacity(n * 36 + 16);
    s.push_str("# Entities\n\n");
    for i in 0..n {
        let _ = writeln!(&mut s, "- [item {i}](&#95;dest_{i})");
    }
    s
}

fn gen_vale_prose(n: usize) -> String {
    let para = "This engineering document describes deterministic static analysis pipelines, incremental cache verification, and zero-copy abstract syntax tree traversal across fourteen programming languages without quadratic blowups or fallback paths.\n\n";
    let mut s = String::with_capacity(n * para.len() + 16);
    s.push_str("# Title\n\n");
    for _ in 0..n {
        s.push_str(para);
    }
    s
}

fn gen_rust_match(n: usize) -> String {
    let mut s = String::with_capacity(n * 40 + 64);
    s.push_str("pub fn big(x: i32) -> i32 {\n    match x {\n");
    for i in 0..n {
        let _ = writeln!(&mut s, "        {i} => x.wrapping_add({i}),");
    }
    s.push_str("        _ => 0,\n    }\n}\n");
    s
}

fn gen_sql_queries(n: usize) -> String {
    let mut s = String::with_capacity(n * 56);
    for i in 0..n {
        let _ = writeln!(
            &mut s,
            "SELECT id, name FROM users_{} WHERE status = {i};",
            i % 32
        );
    }
    s
}

fn gen_toml_sections(n: usize) -> String {
    let mut s = String::with_capacity(n * 56);
    for i in 0..n {
        let _ = writeln!(
            &mut s,
            "[section_{i}]\nkey_{i} = \"val_{i}\"\ncount = {i}\n"
        );
    }
    s
}

fn gen_bash_commands(n: usize) -> String {
    let mut s = String::with_capacity(n * 48 + 48);
    s.push_str("#!/usr/bin/env bash\nset -euo pipefail\n");
    for i in 0..n {
        let _ = writeln!(&mut s, "var_{i}=\"hello_{i}\"\necho \"${{var_{i}}}\"");
    }
    s
}

fn gen_elixir_defs(n: usize) -> String {
    let mut s = String::with_capacity(n * 36 + 32);
    s.push_str("defmodule BigMod do\n");
    for i in 0..n {
        let _ = writeln!(&mut s, "  def fn_{i}(x), do: x + {i}");
    }
    s.push_str("end\n");
    s
}

fn gen_haskell_defs(n: usize) -> String {
    let mut s = String::with_capacity(n * 44 + 32);
    s.push_str("module BigMod where\n\n");
    for i in 0..n {
        let _ = writeln!(&mut s, "fn{i} :: Int -> Int\nfn{i} x = x + {i}");
    }
    s
}

/// Specification for one `(N, 4N)` empirical linearity shape.
#[derive(Clone, Copy)]
pub(crate) struct LinearitySpec {
    pub(crate) shape: &'static str,
    pub(crate) mode: &'static str,
    pub(crate) ext: &'static str,
    pub(crate) n_small: usize,
    pub(crate) n_large: usize,
    pub(super) generator: fn(usize) -> String,
    pub(super) references: &'static [(&'static str, &'static str)],
}

impl LinearitySpec {
    pub(super) fn expected_references(&self, n: usize) -> Option<(&Self, usize)> {
        (!self.references.is_empty()).then_some((self, n))
    }
}

pub(crate) const LINEARITY_SPECS: [LinearitySpec; 25] = [
    LinearitySpec {
        shape: "py_tuple_dict",
        mode: "python",
        ext: "py",
        n_small: 2000,
        n_large: 8000,
        generator: gen_py_tuple_dict,
        references: &[],
    },
    LinearitySpec {
        shape: "py_wide_dict",
        mode: "python",
        ext: "py",
        n_small: 2500,
        n_large: 10000,
        generator: gen_py_wide_dict,
        references: &[],
    },
    LinearitySpec {
        shape: "ts_wide_obj",
        mode: "typescript",
        ext: "ts",
        n_small: 3000,
        n_large: 12000,
        generator: gen_ts_wide_obj,
        references: &[],
    },
    LinearitySpec {
        shape: "go_wide_var",
        mode: "go",
        ext: "go",
        n_small: 2000,
        n_large: 8000,
        generator: gen_go_wide_var,
        references: &[],
    },
    LinearitySpec {
        shape: "yaml_wide_schemas",
        mode: "yaml-vacuum",
        ext: "yaml",
        n_small: 1000,
        n_large: 4000,
        generator: gen_yaml_wide_schemas,
        references: &[],
    },
    LinearitySpec {
        shape: "json_wide_members",
        mode: "json-vacuum",
        ext: "json",
        n_small: 5000,
        n_large: 20000,
        generator: gen_json_wide_members,
        references: &[],
    },
    LinearitySpec {
        shape: "html_wide_elements",
        mode: "html",
        ext: "html",
        n_small: 5000,
        n_large: 20000,
        generator: gen_html_wide_elements,
        references: &[],
    },
    LinearitySpec {
        shape: "css_wide_decls",
        mode: "css",
        ext: "css",
        n_small: 4000,
        n_large: 16000,
        generator: gen_css_wide_decls,
        references: &[],
    },
    LinearitySpec {
        shape: "md_links",
        mode: "markdown",
        ext: "md",
        n_small: 2500,
        n_large: 10000,
        generator: gen_md_links,
        references: &[],
    },
    LinearitySpec {
        shape: "vale_prose",
        mode: "vale",
        ext: "md",
        n_small: 2000,
        n_large: 8000,
        generator: gen_vale_prose,
        references: &[],
    },
    LinearitySpec {
        shape: "rust_match",
        mode: "rust",
        ext: "rs",
        n_small: 3750,
        n_large: 15000,
        generator: gen_rust_match,
        references: &[],
    },
    LinearitySpec {
        shape: "sql_queries",
        mode: "sql",
        ext: "sql",
        n_small: 1250,
        n_large: 5000,
        generator: gen_sql_queries,
        references: &[],
    },
    LinearitySpec {
        shape: "toml_sections",
        mode: "toml",
        ext: "toml",
        n_small: 875,
        n_large: 3500,
        generator: gen_toml_sections,
        references: &[],
    },
    LinearitySpec {
        shape: "bash_commands",
        mode: "bash",
        ext: "sh",
        n_small: 1250,
        n_large: 5000,
        generator: gen_bash_commands,
        references: &[],
    },
    LinearitySpec {
        shape: "elixir_defs",
        mode: "elixir",
        ext: "ex",
        n_small: 1250,
        n_large: 5000,
        generator: gen_elixir_defs,
        references: &[],
    },
    LinearitySpec {
        shape: "haskell_defs",
        mode: "haskell",
        ext: "hs",
        n_small: 1250,
        n_large: 5000,
        generator: gen_haskell_defs,
        references: &[],
    },
    LinearitySpec {
        shape: "tm_match",
        mode: "tastemaker",
        ext: "rs",
        n_small: 3750,
        n_large: 15000,
        generator: gen_rust_match,
        references: &[],
    },
    LinearitySpec {
        shape: "json_members",
        mode: "json",
        ext: "json",
        n_small: 5000,
        n_large: 20000,
        generator: gen_json_wide_members,
        references: &[],
    },
    LinearitySpec {
        shape: "json_reference_lookups",
        mode: "json-vacuum",
        ext: "json",
        n_small: 1024,
        n_large: 4096,
        generator: gen_json_reference_lookups,
        references: &REFERENCES,
    },
    LinearitySpec {
        shape: "yaml_reference_lookups",
        mode: "yaml-vacuum",
        ext: "yaml",
        n_small: 1024,
        n_large: 4096,
        generator: gen_yaml_reference_lookups,
        references: &REFERENCES,
    },
    LinearitySpec {
        shape: "json_swagger_security",
        mode: "json-vacuum",
        ext: "json",
        n_small: 1024,
        n_large: 4096,
        generator: gen_json_swagger_lookups,
        references: &SWAGGER,
    },
    LinearitySpec {
        shape: "yaml_swagger_security",
        mode: "yaml-vacuum",
        ext: "yaml",
        n_small: 1024,
        n_large: 4096,
        generator: gen_yaml_swagger_lookups,
        references: &SWAGGER,
    },
    LinearitySpec {
        shape: "yaml_sorted_mapping",
        mode: "yaml",
        ext: "yaml",
        n_small: 4000,
        n_large: 16000,
        generator: gen_yaml_sorted_mapping,
        references: &[],
    },
    LinearitySpec {
        shape: "yaml_sorted_nested",
        mode: "yaml",
        ext: "yaml",
        n_small: 1000,
        n_large: 4000,
        generator: gen_yaml_sorted_nested,
        references: &[],
    },
    LinearitySpec {
        shape: "yaml_schemas",
        mode: "yaml",
        ext: "yaml",
        n_small: 1000,
        n_large: 4000,
        generator: gen_yaml_wide_schemas,
        references: &[],
    },
];

/// Generate the adversarial files and all pack-specific scaling pairs inside `out`.
pub(crate) fn generate_synthetic_torture_fixtures(out: &Path, scale: f64) -> Result<(), String> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(format!("--scale must be positive and finite (got {scale})"));
    }

    // --- JSON ---
    write_fixture(
        out,
        "json/wide_50k_members.json",
        &gen_json_wide_members(scaled(25_000, scale)),
    )?;
    {
        let depth = 100_usize;
        let mut s = String::with_capacity(depth * 6 + 32);
        for _ in 0..depth {
            s.push_str("{\"a\":");
        }
        s.push_str("{\"type\":\"string\"}");
        for _ in 0..depth {
            s.push('}');
        }
        s.push('\n');
        write_fixture(out, "json/deep_100_nest.json", &s)?;
    }
    {
        let n = scaled(40_000, scale);
        let mut s = String::with_capacity(n * 72 + 128);
        s.push_str("{\"openapi\":\"3.0.3\",\"info\":{\"title\":\"M\",\"version\":\"1\"},\"paths\":{},\"components\":{\"schemas\":{");
        for i in 0..n {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(
                &mut s,
                "\"p{i}\":{{\"type\":\"string\",\"enum\":[\"a\",\"b\",\"c\"],\"description\":\"d{i}\"}}"
            );
        }
        s.push_str("}}}\n");
        write_fixture(out, "json/minified_1line.json", &s)?;
    }

    // --- YAML ---
    {
        let mut s = String::with_capacity(181 * 200);
        for i in 0..180_usize {
            for _ in 0..i {
                s.push_str("  ");
            }
            let _ = writeln!(&mut s, "k{i}:");
        }
        for _ in 0..180_usize {
            s.push_str("  ");
        }
        s.push_str("leaf: ok\n");
        write_fixture(out, "yaml/deep_180_nest.yaml", &s)?;
    }
    write_fixture(
        out,
        "yaml/wide_5k_schemas.yaml",
        &gen_yaml_wide_schemas(scaled(5_000, scale)),
    )?;
    write_fixture(
        out,
        "yaml/swagger2_5k_schemas.yaml",
        &gen_yaml_swagger2_schemas(scaled(5_000, scale)),
    )?;

    // --- Python ---
    write_fixture(
        out,
        "python/wide_20k_dict.py",
        &gen_py_wide_dict(scaled(20_000, scale)),
    )?;
    write_fixture(
        out,
        "python/wide_15k_tuple_dict.py",
        &gen_py_tuple_dict(scaled(15_000, scale)),
    )?;
    {
        let n = scaled(30_000, scale);
        let mut s = String::with_capacity(n * 36 + 16);
        s.push_str("def f(obj):\n");
        for i in 0..n {
            let _ = writeln!(&mut s, "    obj.alpha_{}.beta_{}(1, 2)", i % 64, i % 32);
        }
        write_fixture(out, "python/near_miss_30k_calls.py", &s)?;
    }
    {
        let n = scaled(5_000, scale);
        let mut s = String::with_capacity(n * 24 + 48);
        s.push_str("def chain(seed):\n    v0 = seed\n");
        for i in 1..n {
            let _ = writeln!(&mut s, "    v{i} = v{}", i - 1);
        }
        let _ = writeln!(&mut s, "    return v{}", n - 1);
        write_fixture(out, "python/long_5k_chain.py", &s)?;
    }
    {
        let n = scaled(500, scale);
        let mut s = String::with_capacity(n * 64 + 48);
        s.push_str("def diamonds(c):\n    x = 0\n");
        for i in 0..n {
            let _ = writeln!(
                &mut s,
                "    if c == {i}:\n        x = {i}\n    else:\n        x = {}",
                i + 1
            );
        }
        s.push_str("    return x\n");
        write_fixture(out, "python/cfg_500_diamonds.py", &s)?;
    }
    {
        let n = scaled(15_000, scale);
        let mut s = String::with_capacity(n * 24);
        for i in 0..n {
            let _ = writeln!(&mut s, "import os as os_{i}");
        }
        write_fixture(out, "python/hit_storm_15k_unused.py", &s)?;
    }
    {
        let n = scaled(10_000, scale);
        let mut s = String::with_capacity(n * 36);
        for i in 0..n {
            let _ = writeln!(&mut s, "x_{i} = 1 == None  # noqa: E711");
        }
        write_fixture(out, "python/noqa_storm_10k.py", &s)?;
    }
    {
        let n_ident = scaled(3_000, scale);
        let n_rep = scaled(160_000, scale);
        let chunk = "eval(foo) <script> TODO FIXME ";
        let mut s = String::with_capacity(n_ident * 40 + n_rep * chunk.len() + 16);
        for i in 0..n_ident {
            let _ = writeln!(&mut s, "café_{i} = 'αβγδεζηθ_{i}'");
        }
        s.push_str("BIG = \"");
        for _ in 0..n_rep {
            s.push_str(chunk);
        }
        s.push_str("\"\n");
        write_fixture(out, "python/unicode_and_5mb_literal.py", &s)?;
    }
    {
        let n = scaled(45_000, scale);
        let mut s = String::with_capacity(n * 48 + 16);
        for i in 0..n {
            let _ = writeln!(&mut s, "def fn_{i}(a, b):\n    return a + b + {i}");
        }
        s.push_str("def broken(:\n");
        write_fixture(out, "python/syntax_err_at_end_2mb.py", &s)?;
    }

    // --- TypeScript ---
    {
        let n = scaled(5_000, scale);
        let mut s = String::with_capacity(n * 24 + 48);
        s.push_str("const a0 = /abc/;\n");
        for i in 1..n {
            let _ = writeln!(&mut s, "const a{i} = a{};", i - 1);
        }
        let _ = writeln!(&mut s, "export {{ a{} }};", n - 1);
        write_fixture(out, "ts/long_5k_init_chain.ts", &s)?;
    }
    {
        let n = scaled(500, scale);
        let mut s = String::with_capacity(n * 64 + 64);
        s.push_str("export function diamonds(c: number): number {\n  let x = 0;\n");
        for i in 0..n {
            let _ = writeln!(
                &mut s,
                "  if (c === {i}) {{ x = {i}; }} else {{ x = {}; }}",
                i + 1
            );
        }
        s.push_str("  return x;\n}\n");
        write_fixture(out, "ts/cfg_500_diamonds.ts", &s)?;
    }
    {
        let n = scaled(40_000, scale);
        let mut s = String::with_capacity(n * 16 + 32);
        s.push_str("export function m(o: any) {");
        for i in 0..n {
            let _ = write!(&mut s, "o.f{}(1,2);", i % 64);
        }
        s.push_str("}\n");
        write_fixture(out, "ts/minified_40k_1line.ts", &s)?;
    }
    write_fixture(
        out,
        "ts/wide_25k_obj.ts",
        &gen_ts_wide_obj(scaled(25_000, scale)),
    )?;
    {
        let n = scaled(10_000, scale);
        let mut s = String::with_capacity(n * 54);
        for _ in 0..n {
            s.push_str("// eslint-disable-next-line no-debugger\ndebugger;\n");
        }
        write_fixture(out, "ts/eslint_disable_10k.ts", &s)?;
    }
    {
        let n = scaled(15_000, scale);
        let mut s = String::with_capacity(n * 64 + 96);
        s.push_str("export function App() {\n  const café = 1;\n  return (\n    <div>\n");
        for i in 0..n {
            let _ = writeln!(
                &mut s,
                "      <Card id=\"{i}\" label=\"αβγ_{i}\" flag={{true}} />"
            );
        }
        s.push_str("    </div>\n  );\n}\n");
        write_fixture(out, "ts/unicode_jsx_storm.tsx", &s)?;
    }

    // --- Go ---
    write_fixture(
        out,
        "go/wide_15k_var_block.go",
        &gen_go_wide_var(scaled(15_000, scale)),
    )?;
    {
        let mut s = String::with_capacity(4096);
        s.push_str("package p\n\nimport \"fmt\"\n\nfunc deep(c bool) {\n");
        for i in 0..100_usize {
            let _ = writeln!(&mut s, "if c {{ v{i} := {i}");
        }
        s.push_str("    fmt.Println(v0)\n");
        for i in 0..100_usize {
            let _ = writeln!(&mut s, "    _ = v{}\n}}", 99 - i);
        }
        s.push_str("}\n");
        write_fixture(out, "go/deep_100_scopes.go", &s)?;
    }

    // --- HTML ---
    write_fixture(
        out,
        "html/wide_60k_elements.html",
        &gen_html_wide_elements(scaled(60_000, scale)),
    )?;
    {
        let n = scaled(25_000, scale);
        let mut s = String::with_capacity(n * 44 + 96);
        s.push_str("<!DOCTYPE html><html lang=\"en\"><head><title>M</title></head><body>");
        for i in 0..n {
            let _ = write!(&mut s, "<div class=\"c{}\"><span>s{i}</span></div>", i % 8);
        }
        s.push_str("</body></html>\n");
        write_fixture(out, "html/minified_1line.html", &s)?;
    }

    // --- CSS ---
    write_fixture(
        out,
        "css/wide_40k_decls.css",
        &gen_css_wide_decls(scaled(40_000, scale)),
    )?;
    {
        let n = scaled(10_000, scale);
        let mut s = String::with_capacity(n * 68);
        for i in 0..n {
            let _ = write!(
                &mut s,
                ".c{i}{{color:#123456;margin:4px 8px;padding:2px;display:flex}}"
            );
        }
        s.push('\n');
        write_fixture(out, "css/minified_1line.css", &s)?;
    }

    // --- Markdown / Vale ---
    write_fixture(
        out,
        "md/prose_2mb_vale.md",
        &gen_vale_prose(scaled(8_000, scale)),
    )?;
    write_fixture(
        out,
        "md/entities_links_10k.md",
        &gen_md_links(scaled(10_000, scale)),
    )?;

    // --- Rust ---
    write_fixture(
        out,
        "rust/wide_15k_match.rs",
        &gen_rust_match(scaled(15_000, scale)),
    )?;

    // --- Remaining 5 languages (SQL, TOML, Bash, Elixir, Haskell) ---
    write_fixture(
        out,
        "sql/wide_5k_queries.sql",
        &gen_sql_queries(scaled(5_000, scale)),
    )?;
    write_fixture(
        out,
        "toml/wide_10k_keys.toml",
        &gen_toml_sections(scaled(3_500, scale)),
    )?;
    write_fixture(
        out,
        "bash/wide_10k_cmds.sh",
        &gen_bash_commands(scaled(5_000, scale)),
    )?;
    {
        let depth = 250_usize;
        let mut s = String::with_capacity(depth * 20 + 64);
        s.push_str("#!/usr/bin/env bash\nset -euo pipefail\n");
        for _ in 0..depth {
            s.push_str("if true; then\n");
        }
        s.push_str("echo ok\n");
        for _ in 0..depth {
            s.push_str("fi\n");
        }
        write_fixture(out, "bash/deep_250_nest.sh", &s)?;
    }
    write_fixture(
        out,
        "elixir/wide_5k_defs.ex",
        &gen_elixir_defs(scaled(5_000, scale)),
    )?;
    {
        let depth = 250_usize;
        let mut s = String::with_capacity(depth * 14 + 64);
        s.push_str("defmodule DeepMod do\n  def run(x) do\n");
        for _ in 0..depth {
            s.push_str("if x do\n");
        }
        s.push_str("x\n");
        for _ in 0..depth {
            s.push_str("end\n");
        }
        s.push_str("  end\nend\n");
        write_fixture(out, "elixir/deep_250_nest.ex", &s)?;
    }
    write_fixture(
        out,
        "haskell/wide_5k_defs.hs",
        &gen_haskell_defs(scaled(5_000, scale)),
    )?;
    {
        let depth = 250_usize;
        let mut s = String::with_capacity(depth * 24 + 64);
        s.push_str("module DeepMod where\n\ndeep :: Int -> Int\ndeep x = ");
        for _ in 0..depth {
            s.push_str("if True then (");
        }
        s.push('x');
        for _ in 0..depth {
            s.push_str(") else 0");
        }
        s.push('\n');
        write_fixture(out, "haskell/deep_250_nest.hs", &s)?;
    }

    // --- Linearity N vs 4N pairs ---
    for spec in &LINEARITY_SPECS {
        write_fixture(
            out,
            &format!("linearity/{}_1x.{}", spec.shape, spec.ext),
            &(spec.generator)(scaled(spec.n_small, scale)),
        )?;
        write_fixture(
            out,
            &format!("linearity/{}_4x.{}", spec.shape, spec.ext),
            &(spec.generator)(scaled(spec.n_large, scale)),
        )?;
    }

    Ok(())
}
