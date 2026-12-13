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

/// Structured argument parser selected for these fixtures.
pub(crate) type FixtureParsers<I> = ryo_plan::ParsersService<ryo_plan::ArgumentsService<I>, I>;

/// Operator builders sharing the fixture's recorder.
pub(crate) type FixtureCalls<I> = ryo_plan::OperatorsService<
    ryo_plan::ArgumentsService<I>,
    FixtureParsers<I>,
    ryo_plan::TextOpsService<ryo_plan::ArgumentsService<I>, FixtureParsers<I>, I>,
    I,
>;

/// Plan expansion selected for these fixtures.
pub(crate) type FixtureExpansion<I> = ryo_plan::ExpansionService<
    ryo_relations::CatalogService,
    ryo_operators::OperatorCatalogService<instrumentation::Off>,
    ryo_plan::ArgumentsService<I>,
    FixtureCalls<I>,
    I,
>;

/// Wire the row parser and text builder to the same argument policy.
pub(crate) fn operator_calls<I>(arguments: ryo_plan::ArgumentsService<I>, kit: I) -> FixtureCalls<I>
where
    I: instrumentation::Instruments,
{
    let parsers = ryo_plan::ParsersService::new(arguments.clone(), kit.clone());
    let text = ryo_plan::TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
    ryo_plan::OperatorsService::new(arguments, parsers, text, kit)
}

/// Build the fixture expander with the selected instruments.
pub(crate) fn expansion<I>(
    catalog: ryo_relations::CatalogService,
    operators: ryo_operators::OperatorCatalogService<instrumentation::Off>,
    kit: I,
) -> FixtureExpansion<I>
where
    I: instrumentation::Instruments,
{
    let arguments = ryo_plan::ArgumentsService::new(kit.clone());
    let calls = operator_calls(arguments.clone(), kit.clone());
    ryo_plan::ExpansionService::new(catalog, operators, arguments, calls, kit)
}
