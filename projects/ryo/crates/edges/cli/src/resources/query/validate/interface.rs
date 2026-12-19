//! The command line and executable validation contract.

use crate::outcome::Outcome;

/// The arguments of `query validate`.
#[derive(Clone, Debug, clap::Args)]
#[command(
    after_help = "Examples:\n  ryo query validate --text 'let f = select * from \"function\"; emit f subject file key(file);'"
)]
pub(crate) struct ValidateArguments {
    /// The RyoQL text to check.
    #[arg(long)]
    pub(super) text: String,
}

/// Validate the supplied query and present its verdict.
pub(crate) trait ValidateCommandServicePort {
    /// Check one command line and return its exit outcome.
    fn run(&self, arguments: ValidateArguments) -> Outcome;
}
