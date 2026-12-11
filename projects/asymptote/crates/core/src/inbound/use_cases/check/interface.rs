//! What the `check` use case promises its callers.

use super::errors::CheckError;
use super::types::{CheckReport, CheckRequest};

/// What `check` offers its callers.
pub trait CheckUseCase: Send + Sync {
    /// Runs the product's selected tools and judges what they report against the working-tree lock (or resolves the
    /// tool selection plan without executing tools or writing locks when `CheckMode::Plan` is requested); keeps the
    /// report `up` and `down` read (except under `--diff staged` or `CheckMode::Plan`).
    ///
    /// # Errors
    ///
    /// `Manifest`, `Lock`, `Fold`, `Repository` or `Store` when the product, its lock, its history or its store cannot
    /// be read or written; `NoHead` for `--diff` on a tree with no commit. A tool that fails is no error: its run
    /// says so, and the verdict is undetermined.
    fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError>;
}
