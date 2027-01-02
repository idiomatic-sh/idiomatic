//! Deterministic synthetic fixtures and pinned workload expectations for all 14 languages.

use std::fmt::Write as _;

/// Pinned workload invariants enforced fail-closed per deterministic BMF benchmark.
#[derive(Clone, Copy, Debug)]
pub(super) struct WorkloadExpectation<'a> {
    pub(super) expected_files: usize,
    pub(super) expected_rules: usize,
    pub(super) expected_dedup_hits: usize,
    pub(super) expected_sha256_dedup: &'a str,
    pub(super) min_nodes_visited: u64,
    pub(super) min_anchor_dispatches: u64,
}

pub(super) const PYTHON_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 418,
    expected_dedup_hits: 80,
    expected_sha256_dedup: "f574ea16aa11fa63ab78a04edb0109ad59aabb6392e6a53b9791930b9a9235b3",
    min_nodes_visited: 8_000,
    min_anchor_dispatches: 150,
};

pub(super) const TYPESCRIPT_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 96,
    expected_dedup_hits: 15,
    expected_sha256_dedup: "405a0b1a47d8b77efb7e3a10ecb0d012fc4b9c83b3ab7afb6840c0c2c9246ccb",
    min_nodes_visited: 2_800,
    min_anchor_dispatches: 500,
};

pub(super) const JSON_VACUUM_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 51,
    expected_dedup_hits: 302,
    expected_sha256_dedup: "70dff0cdd0ed7406a196c38407338f1ff4fb72f2f6d95009bda725b83dc7d7dc",
    min_nodes_visited: 2_400,
    min_anchor_dispatches: 150,
};

pub(super) const YAML_VACUUM_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 64,
    expected_dedup_hits: 205,
    expected_sha256_dedup: "bfc68d9f39a63f19624909342bb498fd15d2ff3ede87175d9be32b1f683d3ffd",
    min_nodes_visited: 7_500,
    min_anchor_dispatches: 150,
};

pub(super) const RUST_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 70,
    expected_dedup_hits: 20,
    expected_sha256_dedup: "83b31bd5ac411157e67a39612b0ef4c44145c69f64e97751f49113217ba1a8da",
    min_nodes_visited: 3_500,
    min_anchor_dispatches: 500,
};

pub(super) const GO_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 65,
    expected_dedup_hits: 21,
    expected_sha256_dedup: "2f80354dbb6b22123767a67a0939b66e929950e75c7e8e216c197d4fef39825b",
    min_nodes_visited: 2_800,
    min_anchor_dispatches: 600,
};

pub(super) const ELIXIR_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 90,
    expected_dedup_hits: 40,
    expected_sha256_dedup: "1fa6573b356695f928cba454e2d835731412de5a5108f74d8606ea5e3f9c2927",
    min_nodes_visited: 1_800,
    min_anchor_dispatches: 4_000,
};

pub(super) const HASKELL_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 142,
    expected_dedup_hits: 20,
    expected_sha256_dedup: "9baab325d13edb91de988017dd7fc0185afb9f9c8d2f96bcf91cb2640921c7de",
    min_nodes_visited: 2_100,
    min_anchor_dispatches: 450,
};

pub(super) const BASH_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 132,
    expected_dedup_hits: 40,
    expected_sha256_dedup: "66039dc38b22060c483e0caaafb950fba7f824a69f90818f8e1a1251097cb5ba",
    min_nodes_visited: 1_400,
    min_anchor_dispatches: 800,
};

pub(super) const SQL_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 64,
    expected_dedup_hits: 320,
    expected_sha256_dedup: "55aea3952f5e2fcb3f5b1d7743ba5b3072c88d3076285116e0d0852e8a66ccf3",
    min_nodes_visited: 1_900,
    min_anchor_dispatches: 12_000,
};

pub(super) const CSS_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 78,
    expected_dedup_hits: 20,
    expected_sha256_dedup: "df72cf393f62679edd49684d6425beb7b6021a91f769ed89bf53447888860ec3",
    min_nodes_visited: 900,
    min_anchor_dispatches: 12_000,
};

pub(super) const HTML_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 85,
    expected_dedup_hits: 20,
    expected_sha256_dedup: "4fa95bdf2b17fbd300e971d315d8a84f84efe7ec9faac1f3a46648cf95ba9889",
    min_nodes_visited: 950,
    min_anchor_dispatches: 1_800,
};

pub(super) const MARKDOWN_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 47,
    expected_dedup_hits: 133,
    expected_sha256_dedup: "7067f0e86ef1e35204db5443386a4190e6a531d352e4e7d6aa91d05efc4730e8",
    min_nodes_visited: 550,
    min_anchor_dispatches: 1_200,
};

pub(super) const TOML_EXPECTATION: WorkloadExpectation<'static> = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 45,
    expected_dedup_hits: 14,
    expected_sha256_dedup: "ad07f14743f80cd521d701d752ed0875c2d7f6b77bf40683bda7f2622eb2f929",
    min_nodes_visited: 800,
    min_anchor_dispatches: 400,
};

pub(super) fn synth_python_fixture() -> String {
    let mut out = String::with_capacity(48 * 1024);
    for i in 0..40_usize {
        if writeln!(&mut out, "import os as unused_os_{i}  # noqa: E501").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("\nDATA = {\n");
    for i in 0..250_usize {
        if writeln!(&mut out, "    ({i}, {}): ({}, {}),", i + 1, i + 1, i + 2).is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("}\n\ndef process(obj, flag):\n    total = 0\n");
    for i in 0..250_usize {
        if writeln!(
            &mut out,
            "    total += obj.alpha_{}.beta_{}({i}, flag)",
            i % 16,
            i % 8
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("    return total\n");
    out
}

pub(super) fn synth_typescript_fixture() -> String {
    let mut out = String::with_capacity(48 * 1024);
    out.push_str("export const TABLE = {\n");
    for i in 0..300_usize {
        if writeln!(&mut out, "  key_{i}: {i},").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("};\n");
    for i in 0..120_usize {
        if i % 8 == 0 {
            if writeln!(
                &mut out,
                "export function fn_{i}(x: number) {{ if (x === {i}) {{ return {i}; }} }}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if i % 8 == 1 {
            if writeln!(
                &mut out,
                "export function fn_{i}(x: number): number {{ return x + {i}; return {i}; }}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(
            &mut out,
            "export function fn_{i}(x: number): number {{ if (x === {i}) {{ return {i}; }} return x + 1; }}"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

pub(super) fn synth_json_vacuum_fixture() -> String {
    let mut out = String::with_capacity(48 * 1024);
    out.push_str(
        "{\n  \"openapi\": \"3.0.3\",\n  \"info\": {\"title\": \"Ratchet\", \"version\": \"1.0\"},\n  \"paths\": {},\n  \"components\": {\"schemas\": {\n",
    );
    for i in 0..300_usize {
        if i > 0 {
            out.push_str(",\n");
        }
        if write!(
            &mut out,
            "    \"Schema_{i}\": {{\"type\": \"object\", \"description\": \"schema {i}\"}}"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("\n  }}\n}\n");
    out
}

pub(super) fn synth_yaml_vacuum_fixture() -> String {
    let mut out = String::with_capacity(32 * 1024);
    out.push_str(
        "openapi: '3.0.3'\ninfo:\n  title: Ratchet\n  version: '1.0'\npaths: {}\ncomponents:\n  schemas:\n",
    );
    for i in 0..200_usize {
        if writeln!(
            &mut out,
            "    Schema_{i}:\n      type: object\n      description: schema {i}"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

pub(super) fn synth_rust_fixture() -> String {
    let mut out = String::with_capacity(24 * 1024);
    out.push_str("pub fn dispatch(x: i32) -> i32 {\n    match x {\n");
    for i in 0..160_usize {
        if writeln!(&mut out, "        {i} => x.wrapping_add({i}),").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("        _ => 0,\n    }\n}\n\n");
    for i in 0..60_usize {
        if i % 6 == 0 {
            if writeln!(
                &mut out,
                "pub fn range_{i}() -> std::ops::Range<char> {{ 'a'..'z' }}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if i % 6 == 1 {
            if writeln!(
                &mut out,
                "pub fn parens_{i}(x: i32) -> i32 {{ ((x + {i})) }}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(
            &mut out,
            "pub fn compute_{i}(a: i32, b: i32) -> i32 {{ a.wrapping_add(b).wrapping_add({i}) }}"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

pub(super) fn synth_go_fixture() -> String {
    let mut out = String::with_capacity(24 * 1024);
    out.push_str("package ratchet\n\nimport (\n\t\"fmt\"\n\t_ \"os\"\n)\n\nvar (\n");
    for i in 0..120_usize {
        if writeln!(&mut out, "\tval{i} = fmt.Sprintf(\"%d\", {i})").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str(")\n\n");
    for i in 0..80_usize {
        if i % 8 == 0 {
            if writeln!(
                &mut out,
                "func check{i}(flag bool) bool {{ return flag == true }}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if i % 8 == 1 {
            if writeln!(
                &mut out,
                "func naked{i}() (res int) {{ res = {i}; return }}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(
            &mut out,
            "func compute{i}(x int) int {{ if x > {i} {{ return x + 1 }}; return x + {i} }}"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

pub(super) fn synth_elixir_fixture() -> String {
    let mut out = String::with_capacity(20 * 1024);
    out.push_str("defmodule Ratchet do\n  @moduledoc \"Ratchet workload.\"\n");
    for i in 0..150_usize {
        if i % 15 == 0 {
            if writeln!(
                &mut out,
                "  # TODO: simplify branch {i}\n  def call_{i}(x), do: Alpha.Beta.one() + x + {i}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if i % 15 == 1 {
            if writeln!(
                &mut out,
                "  def call_{i}(x), do: Alpha.Beta.two() + x + 100000 + {i}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(&mut out, "  def fn_{i}(x), do: x + {i}").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("end\n");
    out
}

pub(super) fn synth_haskell_fixture() -> String {
    let mut out = String::with_capacity(20 * 1024);
    out.push_str("module Ratchet where\n\n");
    for i in 0..160_usize {
        if i % 16 == 0 {
            if writeln!(
                &mut out,
                "fmt{i} :: [Int] -> [String]\nfmt{i} = map (\\x -> show x)"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if i % 16 == 1 {
            if writeln!(&mut out, "eta{i} :: Int -> String\neta{i} x = show x").is_err() {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(&mut out, "fn{i} :: Int -> Int\nfn{i} x = x + {i}").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

pub(super) fn synth_bash_fixture() -> String {
    let mut out = String::with_capacity(20 * 1024);
    out.push_str("#!/usr/bin/env bash\nset -euo pipefail\narr=(a b c)\n");
    for i in 0..160_usize {
        if i % 16 == 0 {
            if writeln!(&mut out, "out_{i}=`echo \"item_{i}\"`\necho \"$arr[0]\"").is_err() {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(&mut out, "var_{i}=\"hello_{i}\"\necho \"${{var_{i}}}\"").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

pub(super) fn synth_sql_fixture() -> String {
    let mut out = String::with_capacity(20 * 1024);
    for i in 0..160_usize {
        if i % 16 == 0 {
            if writeln!(
                &mut out,
                "SELECT a.id FROM users_{} a WHERE a.status = {i};",
                i % 16
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if i % 16 == 1 {
            if writeln!(
                &mut out,
                "SELECT id user_id FROM users_{} WHERE status = {i};",
                i % 16
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(
            &mut out,
            "SELECT u.id, u.name FROM users_{} AS u WHERE u.status = {i};",
            i % 16
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

pub(super) fn synth_css_fixture() -> String {
    let mut out = String::with_capacity(20 * 1024);
    for i in 0..160_usize {
        if i % 16 == 0 {
            if writeln!(&mut out, ".fade-{i} {{ opacity: 50%; color: #123456; }}").is_err() {
                unreachable!("writing to String cannot fail");
            }
        } else if i % 16 == 1 {
            if writeln!(&mut out, ".empty-{i} {{}}").is_err() {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(
            &mut out,
            ".cls-{i} {{ color: #123456; margin: 4px 8px; padding: 2px; display: flex; }}"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

pub(super) fn synth_html_fixture() -> String {
    let mut out = String::with_capacity(24 * 1024);
    out.push_str(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head><title>Ratchet</title></head>\n<body>\n",
    );
    for i in 0..180_usize {
        if i % 18 == 0 {
            if writeln!(
                &mut out,
                "<div aria-label=\"Box {i}\"><img src=\"img_{i}.png\"></div>"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(
            &mut out,
            "<div class=\"c{}\" data-id=\"{i}\"><span>item {i}</span></div>",
            i % 16
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}

pub(super) fn synth_markdown_fixture() -> String {
    let mut out = String::with_capacity(18 * 1024);
    out.push_str("# Ratchet Document\n\n");
    for i in 0..120_usize {
        if i % 20 == 0 {
            if writeln!(
                &mut out,
                "### Skipped Level {i}\n\n* First item {i}\n- Mixed marker {i}\n"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(
            &mut out,
            "## Section {i}\n\n- Entry {i} describing deterministic analysis.\n"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

pub(super) fn synth_toml_fixture() -> String {
    let mut out = String::with_capacity(16 * 1024);
    out.push_str(
        "[package]\nname = \"ratchet-demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\ndescription = \"Deterministic TOML ratchet fixture.\"\nlicense = \"MIT\"\n\n[dependencies]\n",
    );
    for i in 0..140_usize {
        if i % 20 == 0 {
            if writeln!(&mut out, "dep_{i} = \"*\"").is_err() {
                unreachable!("writing to String cannot fail");
            }
        } else if i % 20 == 1 {
            if writeln!(&mut out, "dep_{i} = \"\"").is_err() {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(&mut out, "dep_{i} = \"1.0.{i}\"").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("\n[features]\ndefault = []\n");
    for i in 0..80_usize {
        if writeln!(&mut out, "feat_{i} = []").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}
