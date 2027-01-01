//! Passive domain types carried across `BindingServicePort` implementations.

use ryo::query::{Rule, RuleId};
use std::collections::BTreeMap;

/// Diagnostic message payload carried by script evaluation, import, and export errors.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ErrorDetail(pub Box<str>);

/// Logical repository-relative path identifying one host source module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptFile(pub Box<str>);

/// Exact UTF-8 source text of one host source module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Source(pub Box<str>);

/// Named parameter key exposed to an authored query script (or key inside [`ParamValue::Map`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParamKey(pub Box<str>);

/// Scalar UTF-8 string value bound into a host query parameter.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParamText(pub Box<str>);

/// Scalar signed 64-bit integer value bound into a host query parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParamNumber(pub i64);

/// Typed recursive host parameter value injected into an authored query script.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum ParamValue {
    /// Scalar UTF-8 string value.
    Text(ParamText),
    /// Scalar signed 64-bit integer value.
    Number(ParamNumber),
    /// Boolean true value.
    True,
    /// Boolean false value.
    False,
    /// Ordered list of nested parameter values.
    List(Vec<ParamValue>),
    /// Deterministically ordered string-keyed map of nested parameter values.
    Map(BTreeMap<ParamKey, ParamValue>),
}

/// One authored query entry paired with its canonical rule identifier, module source, and parameters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScriptEntry {
    /// Canonical rule identifier stamped onto emitted diagnostics.
    pub id: RuleId,
    /// Logical path of the entry query module.
    pub path: ScriptFile,
    /// Exact UTF-8 source text of the entry query module.
    pub source: Source,
    /// Deterministically ordered host parameters injected into the entry module.
    pub params: BTreeMap<ParamKey, ParamValue>,
}

/// Unified host-language load request covering both single-file and cross-file rules.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Request {
    /// Ordered entry query modules to evaluate.
    pub entries: Vec<ScriptEntry>,
    /// Shared library modules keyed by logical path (unique by construction).
    pub libraries: BTreeMap<ScriptFile, Source>,
}

/// Ordered collection of typed [`Rule`] specifications produced by [`super::interface::BindingServicePort::load`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedRules(pub Vec<Rule>);
