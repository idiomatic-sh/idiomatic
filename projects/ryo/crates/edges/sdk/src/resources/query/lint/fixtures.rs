//! A single given-corpus request without any external reads.
#![cfg(test)]
use super::types::{
    ClosedInventory, Corpus, ProjectAuthorityInputs, QueryRequest, RepositorySource, SourceLanguage,
};
use ryo_language::author::types::{GivenProjectInventory, ProjectSearchScope};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub(super) fn request() -> QueryRequest {
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: PathBuf::from("repository"),
        project_search_scope: ProjectSearchScope::default(),
        rules: BTreeMap::new(),
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Given(Vec::new()),
        beside: Vec::new(),
    }
}
