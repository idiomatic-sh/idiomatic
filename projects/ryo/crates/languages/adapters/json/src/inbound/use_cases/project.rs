//! The repository-level project use case: JSON has no manifests and answers every manifest
//! relation as absent.

pub(crate) mod factory;
mod use_case;

#[cfg(test)]
mod use_case_test;
