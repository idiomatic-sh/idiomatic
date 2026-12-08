//! Check the original registration order and reject incomplete, shuffled or misattributed native evidence.
use super::{Window, inventory, parse};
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
