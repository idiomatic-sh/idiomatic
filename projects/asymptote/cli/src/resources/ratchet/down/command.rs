//! `down`: parses, checks, composes, calls the service, presents.

use crate::outcome::Outcome;

/// The arguments of `down`.
#[derive(Clone, Debug, clap::Args)]
#[command(
    after_help = "Examples:\n  asymptote down\n  asymptote down --tool cargo-clippy\n  asymptote down --plan\n  asymptote down -n\n\nPlan vs dry-run: `--plan` previews the planned lock clears on stdout in the chosen `--format` without writing any lockfiles. `-n`/`--dry-run` previews without writing locks, printing text on stderr (and JSON on stdout)."
)]
pub struct DownArguments {
    /// Drain only resolved findings, and perf records, of this tool; repeat it for more.
    #[arg(long, value_name = "TOOL")]
    tool: Vec<String>,
    /// Preview the planned lock clears without writing any lockfiles.
    #[arg(long)]
    plan: bool,
}

impl DownArguments {
    /// Unpacks the parsed arguments for the sibling schema conversion.
    pub(super) fn into_parts(self) -> (Vec<String>, bool) {
        (self.tool, self.plan)
    }
}

/// Checks the arguments, composes the products, calls each once and shapes their answer, with the outcome the command
/// ends as: an error when a product could not answer.
pub(super) fn answer(
    arguments: DownArguments,
    edge: &crate::edge::Edge,
) -> Result<(impl crate::output::Encoded + use<>, Outcome), Outcome> {
    let root_flag = crate::output::schemas::root_flag(edge);
    let (tool, plan) = arguments.into_parts();
    let request = super::schemas::request(tool, plan, edge);
    let workspace = super::composition::build(
        &request.start,
        &super::connections::connect(&edge.build, &edge.store),
    )
    .map_err(|error| {
        crate::output::schemas::fail_at(
            &asymptote_core::inbound::use_cases::down::errors::DownError::from(error),
            &root_flag,
            Outcome::Error,
        )
    })?;
    // At a workspace root it reaches what `check` reaches there: the root's own tools, then each member.
    let answered = workspace
        .products
        .iter()
        .map(|product| {
            (
                product.path.0.to_string(),
                product.service.down(
                    asymptote_core::inbound::use_cases::down::types::DownRequest {
                        start: product.root.clone(),
                        ..request.clone()
                    },
                ),
            )
        })
        .collect();
    super::schemas::answered(workspace.layout, answered, &root_flag)
}

/// Runs `down`: drains the lock of every finding the last check found fixed, in one lock operation.
pub fn run(arguments: DownArguments, edge: &crate::edge::Edge) -> Outcome {
    match answer(arguments, edge) {
        // A dry run's answer is its plan, which goes where the `--dry-run` switch says.
        Ok(answered) => {
            crate::output::dry_run::present(edge.writing, edge.format, &answered.0, answered.1)
        }
        Err(outcome) => outcome,
    }
}
