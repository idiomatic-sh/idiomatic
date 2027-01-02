//! `JUnit` XML parsing workload builder (200 test cases across 20 testsuites with failures and errors).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{AllocationHarness, build_harness, single_tool_manifest};
use asymptote_core::outbound::lock::fixtures::fake::LockFake;
use asymptote_core::outbound::sources::fixtures::fake::SourcesFake;
use asymptote_core::outbound::tools::fixtures::fake::ToolsFake;
use asymptote_values::domain::manifest::types::Output;

/// Builds a 200-testcase `JUnit` XML workload across 20 testsuites containing 30 failures and 10 errors.
pub(crate) fn workload() -> Result<AllocationHarness, String> {
    let mut xml = String::with_capacity(48_usize * 1024_usize);
    xml.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    xml.push('\n');
    xml.push_str(r#"<testsuites tests="200" failures="30" errors="10">"#);
    xml.push('\n');

    for suite_idx in 0_usize..20_usize {
        let has_error = suite_idx.is_multiple_of(2_usize);
        let suite_failures = if suite_idx < 15_usize {
            2_usize
        } else {
            0_usize
        };
        let suite_errors = usize::from(has_error);
        writeln!(
            xml,
            r#"  <testsuite name="suite_{suite_idx:02}" tests="10" failures="{suite_failures}" errors="{suite_errors}">"#
        )
        .map_err(|error| format!("format testsuite open tag: {error}"))?;
        for case_idx in 0_usize..10_usize {
            let class = format!("pkg.suite_{suite_idx:02}");
            let name = format!("case_{case_idx:02}");
            let file = format!("tests/suite_{suite_idx:02}.rs");
            let line = (case_idx + 1_usize) * 10_usize;
            if suite_idx < 15_usize && case_idx < 2_usize {
                writeln!(
                    xml,
                    r#"    <testcase classname="{class}" name="{name}" file="{file}" line="{line}" time="0.002">"#
                )
                .map_err(|error| format!("format failing testcase open tag: {error}"))?;
                writeln!(
                    xml,
                    r#"      <failure message="assertion failed in {class}::{name}" type="AssertionError">left: 42 &amp; right: 41 at {file}:{line}</failure>"#
                )
                .map_err(|error| format!("format failure element: {error}"))?;
                xml.push_str("    </testcase>\n");
            } else if has_error && case_idx == 9_usize {
                writeln!(
                    xml,
                    r#"    <testcase classname="{class}" name="{name}" file="{file}" line="{line}" time="0.003">"#
                )
                .map_err(|error| format!("format error testcase open tag: {error}"))?;
                writeln!(
                    xml,
                    r#"      <error message="unexpected panic in {class}::{name}" type="Panic">thread panicked at {file}:{line}</error>"#
                )
                .map_err(|error| format!("format error element: {error}"))?;
                xml.push_str("    </testcase>\n");
            } else {
                writeln!(
                    xml,
                    r#"    <testcase classname="{class}" name="{name}" time="0.001" />"#
                )
                .map_err(|error| format!("format passing testcase element: {error}"))?;
            }
        }
        xml.push_str("  </testsuite>\n");
    }
    xml.push_str("</testsuites>\n");

    Ok(build_harness(
        single_tool_manifest("unit", Output::Junit, BTreeMap::new(), BTreeMap::new()),
        ToolsFake::default().answering("unit", 1_i32, &xml),
        SourcesFake::default(),
        Vec::new(),
        LockFake::default(),
    ))
}
