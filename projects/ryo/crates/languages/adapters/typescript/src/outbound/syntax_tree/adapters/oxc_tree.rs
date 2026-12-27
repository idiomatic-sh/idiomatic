//! Zero-shadow-tree Oxc adapter lending native arena nodes through `SyntaxTreeServicePort`.

pub(crate) mod factory;

mod adapter;
mod constants;
mod passes;
mod schemas;
mod types;

#[cfg(test)]
mod adapter_probe_test;
#[cfg(test)]
mod adapter_test;
