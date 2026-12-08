//! Check the original registration order and reject incomplete, shuffled or misattributed native evidence.
use super::{Window, inventory};
use crate::benches::process::parse;
use std::io;

#[test]
fn stock_order_and_resident_input_counts_come_from_the_frozen_table() -> io::Result<()> {
    let table = "performance
second
8 1 ns │ 2 ns │ 1 ns │ 1 ns │ 31 │ 93
32 1 ns │ 2 ns │ 1 ns │ 1 ns │ 31 │ 31
first
8 1 ns │ 2 ns │ 1 ns │ 1 ns │ 31 │ 62
32 1 ns │ 2 ns │ 1 ns │ 1 ns │ 31 │ 31";
    let plan = inventory(&["first", "second"], 8, table)?;
    let rows: Vec<_> = plan
        .iter()
        .map(|[small, large]| (small.name, small.batch, large.batch))
        .collect();
    assert_eq!(rows, [("second", 3, 1), ("first", 2, 1)]);
    for damaged in [
        table.replace("second", "absent"),
        table.replace("93", "92"),
        table.replace("31 │ 93", "30 │ 93"),
        table.replace("\nfirst", "\nsecond"),
    ] {
        assert!(inventory(&["first", "second"], 8, &damaged).is_err());
    }
    Ok(())
}

#[test]
fn native_window_must_match_the_requested_subject_size_batch_and_stack() -> io::Result<()> {
    let window = Window {
        name: "item",
        size: 8,
        batch: 2,
        repeats: 7,
    };
    let requested = "item\t8\t2\t7\t16";
    let capture = format!(
        "GROWTH_NATIVE\t{requested}\nperformance fastest │ slowest │ median │ mean │ samples │ iters\n╰─ item │\n   ╰─ 8 1 ns │ 4 ns │ 2 ns │ 3 ns │ 7 │ 14\nGROWTH_FINISHED\t231\t16\t17"
    );
    assert_eq!(
        parse(&capture, requested, &[window])?
            .first()
            .map(|row| row.mean.as_str()),
        Some("3 ns")
    );
    for damaged in [
        capture.replace("item\t8", "item\t4"),
        capture.replace("\t16\n", "\t32\n"),
        capture.replace("╰─ item", "╰─ wrong"),
        capture.replace("╰─ 8", "╰─ 32"),
        capture.replace("7 │ 14", "6 │ 14"),
        capture.replace("7 │ 14", "7 │ 7"),
        capture.replace("3 ns", "NaN s"),
        capture.replace("GROWTH_FINISHED", "interrupted"),
        capture.replace("231\t16", "231\t32"),
        capture.replace("16\t17", "16\tunknown"),
        format!("{capture}\n{capture}"),
    ] {
        assert!(parse(&damaged, requested, &[window]).is_err());
    }
    Ok(())
}

#[test]
fn flat_and_two_percent_reject_identical_program_paths_before_qualification() -> io::Result<()> {
    let program = std::env::current_exe()?;
    let directory = std::env::temp_dir();
    for qualify in [super::compare_reference, super::qualify] {
        let error = qualify(&["scan"], 256, &program, &program, &directory)
            .expect_err("two source binaries are required");
        assert_eq!(
            error.to_string(),
            "expected signed operations and two distinct source binaries"
        );
    }
    Ok(())
}

#[test]
fn a_new_operation_gets_fourteen_absolute_observations_without_reference_grades() -> io::Result<()>
{
    let table = |name: &str, large: u32| {
        format!(
            "{name}\n256 1 ns │ 1 ns │ 256 ns │ mean │ 31 │ 31\n1024 1 ns │ 1 ns │ {large} ns │ mean │ 31 │ 31"
        )
    };
    for large in [1024, 1030] {
        let matched = table("existing", 1024);
        let current = format!("{matched}\n{}", table("new", large));
        let mut bytes = Vec::new();
        crate::report::qualify(
            crate::report::reference::ScalingPolicy::Unregistered,
            [&["existing"], &["existing", "new"]],
            256,
            |_| Ok(matched.clone()),
            |_| Ok(current.clone()),
            &mut bytes,
        )?;
        let text = String::from_utf8(bytes).map_err(io::Error::other)?;
        let grades: Vec<_> = text
            .lines()
            .filter(|line| line.starts_with("CHECK\t"))
            .collect();
        assert_eq!(grades.len(), 3);
        assert!(grades.iter().all(|line| line.contains("\texisting\t")));
        assert!(text.contains("BUDGET\tUNREGISTERED\tnew\tpackage-keyed-limits"));
        let count: u8 = if large == 1024 { 14 } else { 0 };
        assert!(text.lines().any(|line| line.starts_with("observed new ")
            && line.ends_with(&format!("nonpositive={count}/14"))));
        assert_eq!(
            text.lines()
                .filter(|line| line.contains("subject=new metric=growth-percent candidate="))
                .count(),
            14
        );
        assert!(
            !text
                .lines()
                .any(|line| line.contains("subject=new ") && line.contains("reference="))
        );
    }
    Ok(())
}

#[test]
fn new_operation_declarations_cannot_reuse_a_frozen_operation() -> io::Result<()> {
    let program = std::env::current_exe()?;
    let reference = program
        .parent()
        .ok_or_else(|| io::Error::other("missing test directory"))?;
    let error = super::compare_with_new_operations(
        &["scan"],
        &["scan"],
        256,
        reference,
        &program,
        reference,
    )
    .expect_err("duplicate signed operation must be rejected");
    assert_eq!(error.to_string(), "duplicate signed operation");
    Ok(())
}

#[test]
fn unregistered_budget_keeps_each_observation_and_rejects_a_confirmed_regression() {
    let table = |name: &str, small: u64, large: u64| {
        format!(
            "├─ {name} │ │\n│  ├─ 256 x │ y │ {small} ns │ mean │ 31 │ 31\n│  ╰─ 1024 x │ y │ {large} ns │ mean │ 31 │ 31"
        )
    };
    let historical = table("scan", 256, 2048);
    let mut output = Vec::new();
    let compare = |candidate: &str, sink: &mut Vec<u8>| {
        crate::report::qualify(
            crate::report::reference::ScalingPolicy::Unregistered,
            [&["scan"], &["scan"]],
            256,
            |_| Ok(historical.clone()),
            |_| Ok(candidate.to_owned()),
            sink,
        )
    };
    compare(&historical, &mut output).expect("identical arms");
    let text = String::from_utf8(output).expect("UTF-8 report");
    assert!(text.contains("BUDGET\tUNREGISTERED\tscan\tpackage-keyed-limits"));
    assert!(text.contains("nonpositive=0/14"));
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("CHECK\t"))
            .count(),
        3
    );
    let slower = table("scan", 256, 4096);
    let error = compare(&slower, &mut Vec::new()).expect_err("slower large arm");
    assert!(
        error
            .to_string()
            .contains("confirmed reference regressions")
    );
}
