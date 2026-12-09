//! On-disk findings store adapter under `.ryo_cache/findings.bin`.

pub(crate) mod adapter;
mod constants;
mod schemas;
mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
#[cfg(test)]
mod schemas_test;
