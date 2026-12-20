//! `check`: parses, checks, composes, calls the service, presents.

use asymptote_core::inbound::use_cases::check::types::CheckRequest;

use crate::outcome::Outcome;

/// The arguments of `check`.
#[derive(Debug, clap::Args)]
#[expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "clap fills these fields, the command hands them to the sibling `schemas.rs` and that file's tests read them; `pub` would publish them through the library's public `CheckArguments`, where Tastemaker's `no-public-options` refuses a public `Option`, and private fields would hide them from those tests"
)]
#[command(
    after_help = "Examples:\n  asymptote check --groups edit src/lib.rs\n  asymptote check --groups commit --diff working-tree\n  asymptote check --groups commit --diff staged\n  asymptote check --groups ci --diff origin/main\n  asymptote check --tool cargo-clippy\n  asymptote check --plan --diff origin/main\n  asymptote check --jobs 4\n  asymptote check\n  asymptote check --fix --format sarif\n  asymptote check --groups lint,check\n  asymptote check --groups perf\n  asymptote check --hook pre-commit\n\nGroups and tools: every tool in asymptote.toml declares one or more labels in `groups`; its `output` is read the same in any group. A plain `check` runs every tool, `--groups a,b` runs each tool labelled a or b once, and `--tool <id>` (repeatable, combinable with `--groups`/`--hook` as an intersection) selects only the named tool(s). Tools outside the selection are not run, not reported, and their lock records are not judged. Each selected tool executes its literal argv on every check.\n\nConcurrency: top-level `jobs = N` in asymptote.toml sets the maximum number of tools that may run concurrently (default 1, serial); `--jobs <N>` overrides it for the check. Per-tool `lock = \"<name>\"` prevents tools sharing a lock name from overlapping, and `exclusive = true` runs a tool alone with no other tool executing concurrently. Output order and lockfile results remain identical to serial execution.\n\nPlan vs dry-run: `--plan` resolves tool selection (`--groups`, `--hook`, `--tool`, `--diff`, paths) and prints `RUN`/`SKIP` with reasons without executing any tools or writing any locks. `--dry-run` (`-n`) runs checks normally while withholding lockfile writes.\n\nHooks: the root asymptote.toml's `[hooks]` table maps a git hook to the groups it runs (none when it has no `[hooks]` table, which `--hook` refuses), and `asymptote init` installs a script for each that runs `asymptote check --hook <name>`. Inside a member, `--hook` reads the root's table. Pre-commit runs matching tools (by target or changed lock records) against the index snapshot. Untargeted tools also run for a revision such as --diff origin/main or a full run. Positional paths, --diff working-tree and --diff staged select tools in the chosen groups whose target or lock records changed.\n\nPerf: a tool with `output = \"bmf\"` reports medians with an optional spread (`lower_value`, `upper_value`). A run whose `lower_value` is over its record's best fails; one with no record fails as unseeded (seed it with `asymptote up --reason <why> --tool <id>`); one whose `upper_value` is under the best rewrites the best to the run's `value` in the lock, and passes: this is the one place `check` writes the lock, and only a plain check writes it (positional paths, `--fix`, `--diff` and `--dry-run` never do), so commit it. A run that reports no spread is compared by its `value` alone. A tool's `tolerance-percent` table lets a measure it names rise that many whole percent over its best before the run fails.\n\nWorkspace: at a root whose asymptote.toml names `members` (globs of directories that each hold an asymptote.toml), `check` runs the root's tools, then each member's against its own lock and report, and prefixes each line with the member's path; it ends as the worst of them (2 a tool failed, 1 new or resolved, 0 clean). Inside a member it runs that member alone."
)]
pub struct CheckArguments {
    /// Select targets by Git changes: working-tree (on disk vs HEAD), staged (check the index snapshot), or a revision (merge base to HEAD).
    #[arg(long, value_name = "working-tree|staged|REV", conflicts_with = "files")]
    pub(super) diff: Option<String>,
    /// Select targets matching these literal paths or quoted Git globs, relative to the invoking directory.
    #[arg(value_name = "PATH_OR_GLOB")]
    pub(super) files: Vec<std::path::PathBuf>,
    /// Run each tool's fix command first, saying on stderr each one that fails; the lock is never written.
    #[arg(long)]
    pub(super) fix: bool,
    /// Run only the tools of these groups (the labels the tools carry), comma separated; with none, every tool runs.
    #[arg(long, value_name = "GROUP", value_delimiter = ',')]
    pub(super) groups: Vec<String>,
    /// Run the groups the root asymptote.toml's `[hooks]` maps this git hook to, as the hook `asymptote init`
    /// installs does; not with `--groups`.
    #[arg(long, value_name = "HOOK", conflicts_with = "groups")]
    pub(super) hook: Option<String>,
    /// Maximum number of tools to run concurrently (overrides `jobs` in `asymptote.toml`).
    #[arg(long, value_name = "N")]
    pub(super) jobs: Option<u32>,
    /// Run only this tool (by `id` in `asymptote.toml`); repeat it for more.
    #[arg(long, value_name = "TOOL")]
    pub(super) tool: Vec<String>,
    /// Preview which tools would run or be skipped without executing any tools or writing any locks.
    #[arg(long)]
    pub(super) plan: bool,
}

/// Checks the arguments, composes the products, calls each once and shapes their answer, with the outcome the answer
/// ends the command as; when it cannot answer, the error is said on stderr and its outcome returned. The tools it runs
/// are registered with `on_signal`, which stops them when a SIGINT or SIGTERM ends the command.
pub(super) fn answer(
    arguments: CheckArguments,
    edge: &crate::edge::Edge,
    on_signal: fn(Box<dyn Fn() + Send>),
) -> Result<(impl crate::output::Encoded + use<>, Outcome), Outcome> {
    let root_flag = crate::output::schemas::root_flag(edge);
    let hook = arguments.hook.clone();
    let mut request = super::schemas::with_jobs(
        super::schemas::planned(
            super::schemas::request(
                arguments.diff,
                arguments.files,
                hook.as_deref(),
                arguments.fix,
                arguments.groups,
                arguments.tool,
                edge,
            )
            .map_err(|error| {
                crate::output::schemas::fail_at(&error, &root_flag, Outcome::Failure)
            })?,
            arguments.plan,
        ),
        arguments.jobs,
    )
    .map_err(|error| crate::output::schemas::fail_at(&error, &root_flag, Outcome::Failure))?;
    let refused = |error: asymptote_core::outbound::manifest::errors::ManifestError| {
        crate::output::schemas::fail_at(
            &asymptote_core::inbound::use_cases::check::errors::CheckError::from(error),
            &root_flag,
            Outcome::Error,
        )
    };
    let snapshot = super::connections::staged(&request, on_signal).map_err(|error| {
        crate::output::schemas::fail_at(
            &asymptote_core::inbound::use_cases::check::errors::CheckError::from(error),
            &root_flag,
            Outcome::Error,
        )
    })?;
    request.start = snapshot
        .as_ref()
        .map_or(request.start, |snapshot| snapshot.start().clone());
    // The root's `[hooks]` is read on every check, so a hook mapping a group no tool declares is refused before a
    // commit's hook meets it.
    let table = super::composition::build_hooks(&request.start).map_err(refused)?;
    let request = super::schemas::hooked_request(request, hook.as_deref(), Some(&table))
        .map_err(|error| crate::output::schemas::fail_at(&error, &root_flag, Outcome::Failure))?;
    let workspace = super::composition::build(
        &request.start,
        &super::connections::connect(&edge.build, &edge.store, snapshot.as_ref()),
        on_signal,
    )
    .map_err(refused)?;
    let (declared_groups, declared_tools, bmf_tools) =
        super::composition::build_declared(&workspace).map_err(refused)?;
    super::schemas::known(&request, hook.as_deref(), &declared_groups, &declared_tools)
        .map_err(|error| crate::output::schemas::fail_at(&error, &root_flag, Outcome::Failure))?;
    super::schemas::layout(workspace.layout, edge.format, request.mode)
        .map_err(|error| crate::output::schemas::fail_at(&error, &root_flag, Outcome::Failure))?;
    let checked: Vec<(String, _)> = workspace
        .products
        .iter()
        .map(|product| {
            (
                product.path.0.to_string(),
                product
                    .service
                    .check(CheckRequest {
                        start: product.root.clone(),
                        ..request.clone()
                    })
                    .and_then(|mut report| {
                        report.root = snapshot
                            .as_ref()
                            .map(|snapshot| snapshot.original(&report.root))
                            .transpose()?
                            .unwrap_or(report.root);
                        Ok(report)
                    }),
            )
        })
        .collect();
    // A SARIF log is one product's, rendered here: the format is the edge's choice, never the core's.
    let sarif = super::schemas::sarif_report(edge.format, request.mode, &checked)
        .map(|report| {
            use asymptote_core::outbound::sarif::interface::SarifPort as _;
            let runs: Vec<_> = report.runs.iter().map(|run| run.run.clone()).collect();
            super::composition::build_sarif()
                .write(&report.root, &runs, &report.outcome)
                .map(|log| String::from(log.0))
        })
        .transpose()
        .map_err(|error| {
            crate::output::said(&error);
            Outcome::Error
        })?;
    super::schemas::answered(
        workspace.layout,
        edge,
        request.mode,
        checked,
        sarif,
        &bmf_tools,
    )
}

/// Runs `check`: runs the tools, judges them against the lock, prints each finding and the summary in the format
/// `--format` chose; ends as a failure when something is new or resolved, and as an error when a tool failed.
/// Full failed-tool streams are retained in each product's `.asymptote/cache/check.failures.json`, bound to the
/// exact store digest and check head. JSON output also includes them; terminal summaries keep their concise tails.
pub fn run(
    arguments: CheckArguments,
    edge: &crate::edge::Edge,
    on_signal: fn(Box<dyn Fn() + Send>),
) -> Outcome {
    match answer(arguments, edge, on_signal) {
        Ok(answered) => crate::output::present(edge.format, &answered.0, answered.1),
        Err(outcome) => outcome,
    }
}
