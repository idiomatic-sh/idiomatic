//! Verified artifacts and point counts read from one capture.
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug)]
pub(crate) struct Artifacts {
    pub points: Vec<RecordedPoint>,
    pub operations: BTreeMap<String, u64>,
    pub files: BTreeMap<PathBuf, Vec<u8>>,
    pub inputs: Vec<PathBuf>,
    pub digest: String,
}

#[derive(Debug)]
pub(crate) struct RecordedPoint {
    pub operation: String,
    pub name: String,
    pub counts: PointCounts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PointCounts {
    pub calls: u64,
    pub inputs: u64,
    pub outputs: u64,
}
