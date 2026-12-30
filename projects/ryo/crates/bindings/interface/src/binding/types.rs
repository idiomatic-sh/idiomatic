//! Passive request, module, parameter, and identity types for `QueryBindingServicePort`.

use core::fmt::{Display, Formatter, Result as FmtResult};
use ryo::query::{Flag, HostedRelationSpec, QuerySetting, SdkRuleName};

/// Stable lowercase identifier for a host-language binding adapter (baked into cache keys).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingAdapterId(pub Box<str>);

/// Canonical file extension handled by a host-language binding adapter (including leading `.`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingFileExtension(pub Box<str>);

/// Diagnostic message payload carried by evaluation, import, and export errors.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingErrorDetail(pub Box<str>);

impl Display for BindingErrorDetail {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_ref())
    }
}

/// Logical repository-relative path identifying one host-language source module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingModulePath(pub Box<str>);

/// Exact UTF-8 source text of one host-language module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingSourceText(pub Box<str>);

/// One named host-language source module (either an entry query module or a shared library).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingModule {
    /// Logical module path used for diagnostics and `load(...)` resolution.
    pub path: BindingModulePath,
    /// Exact UTF-8 source text of the module.
    pub source: BindingSourceText,
}

/// Named parameter key exposed to an authored query script.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingParamKey(pub Box<str>);

/// Scalar UTF-8 string value bound into a host query parameter.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingParamText(pub Box<str>);

/// Scalar signed 64-bit integer value bound into a host query parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingParamInt(pub i64);

/// Boolean flag value bound into a host query parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingParamFlag(pub Flag);

/// Typed host parameter value injected into an authored query script.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BindingParamValue {
    /// Scalar UTF-8 string value.
    Text(BindingParamText),
    /// Scalar signed 64-bit integer value.
    Number(BindingParamInt),
    /// Explicit raised/lowered flag value.
    Flag(BindingParamFlag),
    /// Ordered list of UTF-8 string values.
    TextList(Vec<BindingParamText>),
    /// Ordered list of signed 64-bit integer values.
    NumberList(Vec<BindingParamInt>),
}

/// One named typed parameter injected into a single [`BindingRuleEntry`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BindingParam {
    /// Parameter identifier.
    pub key: BindingParamKey,
    /// Typed parameter value.
    pub value: BindingParamValue,
}

/// One authored query entry paired with its canonical rule name and host parameters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BindingRuleEntry {
    /// Canonical rule identifier mapped onto `ryo::query::QueryRule`.
    pub rule_name: SdkRuleName,
    /// Entry host-language module producing the query specification.
    pub entry_module: BindingModule,
    /// Typed host parameters visible to `entry_module`.
    pub params: Vec<BindingParam>,
}

/// Request translating authored host-language scripts into a Stage-1 [`ryo::query::QueryPackSpec`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BindingLoadRequest {
    /// Ordered query entry modules to evaluate.
    pub entries: Vec<BindingRuleEntry>,
    /// Shared library modules importable by entry and library scripts.
    pub libraries: Vec<BindingModule>,
    /// Execution settings forwarded into the resulting [`ryo::query::QueryPackSpec`].
    pub settings: Vec<QuerySetting>,
}

/// Request translating authored host-language scripts into a 2-stage [`ryo::query::MultiFilePackSpec`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BindingMultiLoadRequest {
    /// Ordered multi-stage query entry modules to evaluate.
    pub entries: Vec<BindingRuleEntry>,
    /// Shared library modules importable by entry and library scripts.
    pub libraries: Vec<BindingModule>,
    /// Caller-hosted relation schemas forwarded into the resulting [`ryo::query::MultiFilePackSpec`].
    pub hosted_specs: Vec<HostedRelationSpec>,
}
