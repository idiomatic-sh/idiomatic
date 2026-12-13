//! Plan lowering replay suites and operation growth benchmarks.

pub(crate) mod expansion;
pub(crate) mod kind_check;
pub(crate) mod lower;
pub(crate) mod partition;
pub(crate) mod passes;
pub(crate) mod typing;

use ryo_replay::ReplayError;

/// Change one placement, keeping the scope counts, rule identities and rows intact.
fn change_cut(row: &mut String) -> Result<(), ReplayError> {
    let (_, after) = row
        .split_once("\tcut=")
        .ok_or_else(|| ReplayError::new("missing plan cut"))?;
    let cut = after
        .split(['\t', '\n'])
        .next()
        .ok_or_else(|| ReplayError::new("missing cut value"))?;
    let wrong = if cut == "file-local" {
        "project-only"
    } else {
        "file-local"
    };
    *row = row.replacen(&format!("\tcut={cut}"), &format!("\tcut={wrong}"), 1);
    Ok(())
}

/// Change one projected name without changing the column count or any later fields.
fn change_heading(rows: &mut [String]) -> Result<(), ReplayError> {
    let row = rows
        .first_mut()
        .ok_or_else(|| ReplayError::new("no heading row"))?;
    let (before, fields) = row
        .split_once("\theadings=")
        .ok_or_else(|| ReplayError::new("missing projected headings"))?;
    let end = fields.find([',', '\t', '\n']).unwrap_or(fields.len());
    let (first, rest) = fields.split_at(end);
    *row = format!("{before}\theadings={first}_wrong{rest}");
    Ok(())
}

/// Logical summaries expose totals only. Keep all binding sizes and mapped steps unchanged.
fn change_merged_nodes(rows: &mut [String]) -> Result<(), ReplayError> {
    let row = rows
        .first_mut()
        .ok_or_else(|| ReplayError::new("no logical result"))?;
    let (before, after) = row
        .split_once("\tnodes=")
        .ok_or_else(|| ReplayError::new("missing merged nodes"))?;
    let (nodes, rest) = after
        .split_once('\t')
        .ok_or_else(|| ReplayError::new("missing logical mapping"))?;
    let count = nodes
        .parse::<usize>()
        .map_err(|error| ReplayError::new(error.to_string()))?;
    *row = format!("{before}\tnodes={}\t{rest}", count ^ 1_usize);
    Ok(())
}
