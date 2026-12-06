//! Records written in the capture manifest.
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Deserialize)]
pub(super) struct Manifest {
    pub corpus_revision: String,
    pub engine_revision: String,
    pub files: Vec<Artifact>,
    #[serde(default)]
    pub points: Vec<Expectation>,
    #[serde(default)]
    pub operations: BTreeMap<String, u64>,
}

#[derive(Deserialize)]
pub(super) struct Artifact {
    pub path: PathBuf,
    pub roles: Vec<Role>,
    pub sha256: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct Expectation {
    pub operation: String,
    pub point: String,
    pub calls: u64,
    pub rows_in: u64,
    pub rows_out: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Role {
    Input,
    Expected,
    #[serde(other)]
    Other,
}
