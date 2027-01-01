//! Profiled `SelectServicePort` facade and fluent builders for scopes, modifiers, cross-file selectors, and `Query`.

use super::concepts::lower::interface::LowerServicePort;
use super::constants::{
    ALL_SYNTAX_FACTS, AUTO_BIND_PREFIX, DIGIT_BYTES, SCOPED_MODULE_PREFIX, SCOPED_VAR_INFIX,
    VAR_PREFIX,
};
use super::errors::ArenaLowerError;
use super::interface::SelectServicePort;
use super::schema::{CaptureDigits, CountThreshold};
use super::types::{
    Arm, AutoKey, CountInput, CountPred, CountSelector, CrossOperation, CrossSelector, DistinctBy,
    EmitField, EmitValue, GlobScope, Kinds, LanguageScope, MatchKey, MatchKeySide, NodeVar,
    NodeVarKind, Property, Query, RuleScope, Selector, Stage, SyntaxFact, TextInput, ValueMod,
};
use crate::query_builder::schema::{ColumnName, MultiQuerySpec};
use crate::query_builder::types::{
    CaptureName, DirectiveArg, FactProperty, IntLiteral, LineScope, LiteralText, OrderComparison,
    RegexPattern, SelectorLanguage, SuppressionPolicy, SuppressionScope,
};
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher as _;

/// Append decimal digits of `value` onto `out` without `format!` or `&mut` helper parameters.
fn push_var_digits(mut out: TextInput, n: CaptureDigits) -> TextInput {
    let mut n = n.0;
    if n == 0_u128 {
        out.0.push(char::from(DIGIT_BYTES[0]));
        return out;
    }
    let mut digits = [0_u8; 39_usize];
    let mut len = 0_usize;
    while n > 0_u128 {
        let digit = match n % 10_u128 {
            0_u128 => DIGIT_BYTES[0],
            1_u128 => DIGIT_BYTES[1],
            2_u128 => DIGIT_BYTES[2],
            3_u128 => DIGIT_BYTES[3],
            4_u128 => DIGIT_BYTES[4],
            5_u128 => DIGIT_BYTES[5],
            6_u128 => DIGIT_BYTES[6],
            7_u128 => DIGIT_BYTES[7],
            8_u128 => DIGIT_BYTES[8],
            _ => DIGIT_BYTES[9],
        };
        if let Some(slot) = digits.get_mut(len) {
            *slot = digit;
        }
        len += 1_usize;
        n /= 10_u128;
    }
    if let Some(slice) = digits.get(..len) {
        slice.iter().rev().for_each(|&b| out.0.push(char::from(b)));
    }
    out
}

impl NodeVar {
    /// Allocate a 128-bit random auto-bound handle (canonicalized deterministically during lowering).
    pub(crate) fn fresh_auto() -> Self {
        let hi = u128::from(RandomState::new().hash_one(0_u64));
        let lo = u128::from(RandomState::new().hash_one(1_u64));
        Self {
            kind: NodeVarKind::Auto(AutoKey((hi << 64_u32) | lo)),
        }
    }

    /// Format a deterministic `CaptureName` for `self` (`_var_{ord}`, `_b{ord}`, or `_m{scope}_v{ord}`).
    pub(crate) fn capture_name(self) -> CaptureName {
        match self.kind {
            NodeVarKind::Auto(tag) => {
                let mut out = String::with_capacity(AUTO_BIND_PREFIX.len() + 39_usize);
                out.push_str(AUTO_BIND_PREFIX);
                CaptureName::from(push_var_digits(TextInput(out), CaptureDigits(tag.0)).0)
            }
            NodeVarKind::Scoped { scope, ordinal } if scope == Count::ZERO => {
                let mut out = String::with_capacity(VAR_PREFIX.len() + 20_usize);
                out.push_str(VAR_PREFIX);
                CaptureName::from(push_var_digits(TextInput(out), CaptureDigits::from(ordinal)).0)
            }
            NodeVarKind::Scoped { scope, ordinal } => {
                let mut out = String::with_capacity(
                    SCOPED_MODULE_PREFIX.len() + SCOPED_VAR_INFIX.len() + 32_usize,
                );
                out.push_str(SCOPED_MODULE_PREFIX);
                let mut out = push_var_digits(TextInput(out), CaptureDigits::from(scope)).0;
                out.push_str(SCOPED_VAR_INFIX);
                CaptureName::from(push_var_digits(TextInput(out), CaptureDigits::from(ordinal)).0)
            }
        }
    }
}

impl SyntaxFact {
    /// Closed catalog of all 41 syntax properties in canonical order.
    pub const ALL: [Self; 41] = ALL_SYNTAX_FACTS;
}

impl Property {
    /// Convert a public [`Property`] into internal `FactProperty`.
    pub(crate) fn into_fact(self) -> FactProperty {
        match self {
            Self::Fact(syntax) => FactProperty::Fact(SyntaxProperty::from(syntax)),
            Self::File => FactProperty::File,
            Self::FileLines => FactProperty::FileLines,
            Self::FileExecutable => FactProperty::FileExecutable,
            Self::FileModule => FactProperty::FileModule,
            Self::FileReadable => FactProperty::FileReadable,
            Self::Text => FactProperty::Text,
            Self::Op => FactProperty::Op,
            Self::FieldIndex => FactProperty::FieldIndex,
            Self::Start => FactProperty::Start,
            Self::End => FactProperty::End,
            Self::Line => FactProperty::Line,
            Self::EndLine => FactProperty::EndLine,
            Self::Column => FactProperty::Column,
        }
    }
}

/// Convert `usize` count to `IntLiteral` saturating at `i64::MAX`.
fn count_to_int(raw: CountInput) -> IntLiteral {
    match i64::try_from(raw.0) {
        Ok(val) => IntLiteral::from(val),
        Err(_) => IntLiteral::from(i64::MAX),
    }
}

/// Convert `CountPred` into `CountThreshold`.
fn count_pred_parts(pred: CountPred) -> CountThreshold {
    let (comparison, raw) = match pred {
        CountPred::Eq(n) => (OrderComparison::Equal, n),
        CountPred::Not(n) => (OrderComparison::Unequal, n),
        CountPred::Gt(n) => (OrderComparison::Greater, n),
        CountPred::Ge(n) => (OrderComparison::AtLeast, n),
        CountPred::Lt(n) => (OrderComparison::Less, n),
        CountPred::Le(n) => (OrderComparison::AtMost, n),
    };
    CountThreshold {
        comparison,
        threshold: count_to_int(raw),
    }
}

/// Build `SuppressionPolicy::Comments` from rule ids and regex patterns.
fn build_comments_policy(
    rules: impl IntoIterator<Item = impl Into<TextInput>>,
    directive: TextInput,
    entry: TextInput,
) -> SuppressionPolicy {
    SuppressionPolicy::Comments {
        rules: rules
            .into_iter()
            .map(|r| LiteralText::from(r.into().0))
            .collect(),
        directive: RegexPattern::from(directive.0),
        entry: RegexPattern::from(entry.0),
    }
}

/// Build `SuppressionPolicy::AuditComments` from rule ids and regex patterns.
fn build_audit_policy(
    rules: impl IntoIterator<Item = impl Into<TextInput>>,
    directive: TextInput,
    entry: TextInput,
) -> SuppressionPolicy {
    SuppressionPolicy::AuditComments {
        rules: rules
            .into_iter()
            .map(|r| LiteralText::from(r.into().0))
            .collect(),
        directive: RegexPattern::from(directive.0),
        entry: RegexPattern::from(entry.0),
    }
}

/// Profiled facade implementing `SelectServicePort`.
pub(super) struct SelectService<L, I> {
    /// Internal arena-to-plan lowering core.
    lower: L,
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<L, I> SelectService<L, I>
where
    L: LowerServicePort,
    I: Instruments,
{
    /// Bind the internal lowering core and caller instrumentation.
    pub(super) const fn new(lower: L, instruments: I) -> Self {
        Self { lower, instruments }
    }
}

impl<L, I> SelectServicePort for SelectService<L, I>
where
    L: LowerServicePort,
    I: Instruments,
{
    fn lower(&self, query: impl Into<Query>) -> Result<MultiQuerySpec, ArenaLowerError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.lower.lower(query.into())
            })
    }

    fn lower_rule(
        &self,
        query: impl Into<Query>,
        rule_ordinal: Count,
    ) -> Result<MultiQuerySpec, ArenaLowerError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.lower.lower_rule(query.into(), rule_ordinal)
            })
    }
}

impl<T> ValueMod<T> {
    /// Exact equality modifier.
    #[must_use = "use the returned fluent selector or query value"]
    pub const fn exact(value: T) -> Self {
        Self::Exact(value)
    }
    /// Negation modifier (`not_(x)`).
    #[must_use = "use the returned fluent selector or query value"]
    pub const fn not_(value: T) -> Self {
        Self::Not(value)
    }
    /// Strictly greater than modifier (`gt(x)`).
    #[must_use = "use the returned fluent selector or query value"]
    pub const fn gt(value: T) -> Self {
        Self::Gt(value)
    }
    /// Greater than or equal modifier (`ge(x)`).
    #[must_use = "use the returned fluent selector or query value"]
    pub const fn ge(value: T) -> Self {
        Self::Ge(value)
    }
    /// Strictly less than modifier (`lt(x)`).
    #[must_use = "use the returned fluent selector or query value"]
    pub const fn lt(value: T) -> Self {
        Self::Lt(value)
    }
    /// Less than or equal modifier (`le(x)`).
    #[must_use = "pass ValueMod to a Selector predicate"]
    pub const fn le(value: T) -> Self {
        Self::Le(value)
    }
}

impl CountPred {
    /// Exact count (`= n`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn eq(n: impl Into<CountInput>) -> Self {
        Self::Eq(n.into())
    }
    /// Negated exact count (`!= n`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn not_(n: impl Into<CountInput>) -> Self {
        Self::Not(n.into())
    }
    /// Strictly greater than `n` (`> n`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn gt(n: impl Into<CountInput>) -> Self {
        Self::Gt(n.into())
    }
    /// Greater than or equal to `n` (`>= n`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn ge(n: impl Into<CountInput>) -> Self {
        Self::Ge(n.into())
    }
    /// Strictly less than `n` (`< n`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn lt(n: impl Into<CountInput>) -> Self {
        Self::Lt(n.into())
    }
    /// Less than or equal to `n` (`<= n`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn le(n: impl Into<CountInput>) -> Self {
        Self::Le(n.into())
    }
}

impl LanguageScope {
    /// Narrow this language scope to files or directories (`trailing '/'`) matching `pattern`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn glob(self, pattern: impl Into<TextInput>) -> GlobScope {
        let mut scope = Selector::glob(pattern);
        scope.selector.language = SelectorLanguage::Named(self.language);
        scope
    }
    /// Narrow this language scope to whole-file raw byte matching without AST parsing.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn contents(self) -> Selector {
        let mut selector = Selector::contents();
        selector.language = SelectorLanguage::Named(self.language);
        selector
    }
    /// Narrow this language scope to line-by-line lexical matching.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn line(self) -> Selector {
        self.line_in(LineScope::Any)
    }
    /// Narrow this language scope to scoped line-by-line lexical matching.
    #[must_use = "use the returned fluent selector or query value"]
    pub(crate) fn line_in(self, scope: LineScope) -> Selector {
        let mut selector = Selector::line_in(scope);
        selector.language = SelectorLanguage::Named(self.language);
        selector
    }
    /// Narrow this language scope to lines outside any AST node in `kinds`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn line_outside(self, kinds: impl IntoIterator<Item = impl Into<TextInput>>) -> Selector {
        self.line_in(LineScope::Outside(
            kinds.into_iter().map(|k| k.into().0.into()).collect(),
        ))
    }
    /// Narrow this language scope to lines inside any AST node in `kinds`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn line_inside(self, kinds: impl IntoIterator<Item = impl Into<TextInput>>) -> Selector {
        self.line_in(LineScope::Inside(
            kinds.into_iter().map(|k| k.into().0.into()).collect(),
        ))
    }
    /// Narrow this language scope to AST structural matching on `kinds`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn ast(self, kinds: impl Into<Kinds>) -> Selector {
        let mut selector = Selector::ast(kinds);
        selector.language = SelectorLanguage::Named(self.language);
        selector
    }
    /// Narrow this language scope to a wildcard target (valid inside nested `Branch` targets).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn any(self) -> Selector {
        self.ast(Kinds::wildcard())
    }
}

impl GlobScope {
    /// Add an inclusion path glob filter.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn path_glob(mut self, pattern: impl Into<TextInput>) -> Self {
        self.selector = self.selector.path_glob(pattern);
        self
    }
    /// Exclude files matching `pattern` from this glob scope.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn exclude(mut self, pattern: impl Into<TextInput>) -> Self {
        self.selector = self.selector.exclude(pattern);
        self
    }
    /// Require file path to match regex `pat`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn path_matches(mut self, pat: impl Into<TextInput>) -> Self {
        self.selector = self.selector.path_matches(pat);
        self
    }
    /// Forbid file path from matching regex `pat`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn path_excludes(mut self, pat: impl Into<TextInput>) -> Self {
        self.selector = self.selector.path_excludes(pat);
        self
    }
    /// Require file path to start with `prefix`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn path_prefix(mut self, prefix: impl Into<TextInput>) -> Self {
        self.selector = self.selector.path_prefix(prefix);
        self
    }
    /// Require file path to end with `suffix`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn path_suffix(mut self, suffix: impl Into<TextInput>) -> Self {
        self.selector = self.selector.path_suffix(suffix);
        self
    }
    /// Require module path to match `pattern`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn module_glob(mut self, pattern: impl Into<TextInput>) -> Self {
        self.selector = self.selector.module_glob(pattern);
        self
    }
    /// Require the executable permission bit on matched files.
    #[must_use = "narrow with contents/line/ast or convert into Selector/Query"]
    pub fn require_executable(mut self) -> Self {
        self.selector = self.selector.require_executable();
        self
    }
    /// Forbid the executable permission bit on matched files.
    #[must_use = "narrow with contents/line/ast or convert into Selector/Query"]
    pub fn forbid_executable(mut self) -> Self {
        self.selector = self.selector.forbid_executable();
        self
    }
    /// Require the readable permission bit on matched files.
    #[must_use = "narrow with contents/line/ast or convert into Selector/Query"]
    pub fn require_readable(mut self) -> Self {
        self.selector = self.selector.require_readable();
        self
    }
    /// Forbid the readable permission bit on matched files.
    #[must_use = "narrow with contents/line/ast or convert into Selector/Query"]
    pub fn forbid_readable(mut self) -> Self {
        self.selector = self.selector.forbid_readable();
        self
    }
    /// Require companion `filename` in each matched directory (`glob(".../")`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn has_file(mut self, filename: impl Into<TextInput>) -> Self {
        self.selector = self.selector.has_file(filename);
        self
    }
    /// Forbid companion `filename` in each matched directory (`glob(".../")`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn no_file(mut self, filename: impl Into<TextInput>) -> Self {
        self.selector = self.selector.no_file(filename);
        self
    }
    /// Project an extra named payload field onto findings emitted by this glob scope.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn with_field(mut self, name: impl Into<TextInput>, value: impl Into<EmitValue>) -> Self {
        self.selector = self.selector.with_field(name, value);
        self
    }
    /// Suppress findings covered by scoped attribute `argument`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_scoped(mut self, argument: impl Into<TextInput>) -> Self {
        self.selector = self.selector.suppress_scoped(argument);
        self
    }
    /// Suppress findings covered by scoped attribute `argument` on `binding`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_scoped_on(mut self, argument: impl Into<TextInput>, binding: NodeVar) -> Self {
        self.selector = self.selector.suppress_scoped_on(argument, binding);
        self
    }
    /// Suppress findings matching pack-defined comment directives.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_comments(
        mut self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.selector = self.selector.suppress_comments(rules, directive, entry);
        self
    }
    /// Audit unused or duplicate comment directives.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_audit_comments(
        mut self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.selector = self
            .selector
            .suppress_audit_comments(rules, directive, entry);
        self
    }
    /// Narrow this file-glob scope forward into whole-file `Contents` matching.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn contents(mut self) -> Selector {
        self.selector.stage = Stage::Contents;
        self.selector
    }
    /// Narrow this file-glob scope forward into `Line(LineScope::Any)` matching.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn line(self) -> Selector {
        self.line_in(LineScope::Any)
    }
    /// Narrow this file-glob scope forward into `Line(scope)` matching.
    #[must_use = "use the returned fluent selector or query value"]
    pub(crate) fn line_in(mut self, scope: LineScope) -> Selector {
        self.selector.stage = Stage::Line(scope);
        self.selector
    }
    /// Narrow this file-glob scope forward into lines outside `kinds`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn line_outside(self, kinds: impl IntoIterator<Item = impl Into<TextInput>>) -> Selector {
        self.line_in(LineScope::Outside(
            kinds.into_iter().map(|k| k.into().0.into()).collect(),
        ))
    }
    /// Narrow this file-glob scope forward into lines inside `kinds`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn line_inside(self, kinds: impl IntoIterator<Item = impl Into<TextInput>>) -> Selector {
        self.line_in(LineScope::Inside(
            kinds.into_iter().map(|k| k.into().0.into()).collect(),
        ))
    }
    /// Narrow this file-glob scope forward into AST matching on `kinds`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn ast(mut self, kinds: impl Into<Kinds>) -> Selector {
        self.selector.stage = Stage::Ast;
        if let Some(root) = self.selector.arena.nodes.first_mut() {
            root.kinds = kinds.into().selection;
        }
        self.selector
    }
    /// Finalize this file/directory glob directly as a [`Selector`] without reading file contents.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn into_selector(self) -> Selector {
        self.selector
    }
}

impl CountSelector {
    /// Start a repo-wide cardinality query over `source` keyed by `key`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn count_by(
        source: Selector,
        key: impl Into<MatchKeySide>,
        threshold: impl Into<CountPred>,
    ) -> Self {
        Self::count_by_many(source, [key.into()], threshold)
    }
    /// Start a repo-wide cardinality query over `source` keyed by one or more `keys`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn count_by_many(
        source: Selector,
        keys: impl IntoIterator<Item = impl Into<MatchKeySide>>,
        threshold: impl Into<CountPred>,
    ) -> Self {
        let CountThreshold {
            comparison,
            threshold,
        } = count_pred_parts(threshold.into());
        Self {
            source,
            keys: keys.into_iter().map(Into::into).collect(),
            distinct: DistinctBy::AllRows,
            comparison,
            threshold,
            payload_fields: Vec::new(),
            suppression: SuppressionPolicy::None,
            scope: RuleScope::ContentHash,
        }
    }
    /// Count distinct values of `key` per group instead of counting all rows.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn distinct(mut self, key: impl Into<MatchKeySide>) -> Self {
        self.distinct = DistinctBy::By(key.into());
        self
    }
    /// Set group cardinality threshold (`usize` or `CountPred`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn count(mut self, threshold: impl Into<CountPred>) -> Self {
        let CountThreshold {
            comparison,
            threshold: rhs,
        } = count_pred_parts(threshold.into());
        self.comparison = comparison;
        self.threshold = rhs;
        self
    }
    /// Project an extra named payload field onto group findings.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn with_field(mut self, name: impl Into<TextInput>, value: impl Into<EmitValue>) -> Self {
        self.payload_fields.push(EmitField {
            name: ColumnName::from(name.into().0),
            value: value.into(),
        });
        self
    }
    /// Attach a per-arm suppression policy to `self`.
    #[must_use = "use the returned fluent selector or query value"]
    pub(crate) fn suppress(mut self, policy: SuppressionPolicy) -> Self {
        self.suppression = policy;
        self
    }
    /// Suppress findings covered by scoped attribute `argument` on the finding range.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_scoped(self, argument: impl Into<TextInput>) -> Self {
        self.suppress(SuppressionPolicy::Scoped {
            argument: DirectiveArg::from(argument.into().0),
            scope: SuppressionScope::Finding,
        })
    }
    /// Suppress findings covered by scoped attribute `argument` on `binding`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_scoped_on(self, argument: impl Into<TextInput>, binding: NodeVar) -> Self {
        self.suppress(SuppressionPolicy::Scoped {
            argument: DirectiveArg::from(argument.into().0),
            scope: SuppressionScope::Binding(binding.capture_name()),
        })
    }
    /// Suppress findings matching pack-defined comment directives.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_comments(
        self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.suppress(build_comments_policy(rules, directive.into(), entry.into()))
    }
    /// Audit unused or duplicate comment directives.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_audit_comments(
        self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.suppress(build_audit_policy(rules, directive.into(), entry.into()))
    }
}

impl CrossSelector {
    /// Cross-file keyed match (`left` matched with `right` on `on`).
    #[must_use = "use the returned fluent selector or query value"]
    pub const fn matching(left: Selector, right: Selector, on: MatchKey) -> Self {
        Self {
            operation: CrossOperation::Matching { left, right, on },
            payload_fields: Vec::new(),
            suppression: SuppressionPolicy::None,
            scope: RuleScope::ContentHash,
        }
    }
    /// Cross-file hash anti-join (`left` minus `right` on `on`).
    #[must_use = "use the returned fluent selector or query value"]
    pub const fn without(left: Selector, right: Selector, on: MatchKey) -> Self {
        Self {
            operation: CrossOperation::Without { left, right, on },
            payload_fields: Vec::new(),
            suppression: SuppressionPolicy::None,
            scope: RuleScope::ContentHash,
        }
    }
    /// Cross-file directed-graph cycle detection over `edges` (`from -> to`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn cycles(
        edges: Selector,
        from: impl Into<MatchKeySide>,
        to: impl Into<MatchKeySide>,
    ) -> Self {
        Self {
            operation: CrossOperation::Cycles {
                edges,
                from: from.into(),
                to: to.into(),
            },
            payload_fields: Vec::new(),
            suppression: SuppressionPolicy::None,
            scope: RuleScope::ContentHash,
        }
    }
    /// Cross-file directed-graph distinct reachable destination count over `edges` (`from -> to`).
    #[must_use = "use the returned fluent selector or query value"]
    pub fn reachable_count(
        edges: Selector,
        from: impl Into<MatchKeySide>,
        to: impl Into<MatchKeySide>,
        threshold: impl Into<CountPred>,
    ) -> Self {
        Self {
            operation: CrossOperation::ReachableCount {
                edges,
                from: from.into(),
                to: to.into(),
                threshold: threshold.into(),
            },
            payload_fields: Vec::new(),
            suppression: SuppressionPolicy::None,
            scope: RuleScope::ContentHash,
        }
    }
    /// Project an extra named payload field onto cross-file findings.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn with_field(mut self, name: impl Into<TextInput>, value: impl Into<EmitValue>) -> Self {
        self.payload_fields.push(EmitField {
            name: ColumnName::from(name.into().0),
            value: value.into(),
        });
        self
    }
    /// Attach a per-arm suppression policy to `self`.
    #[must_use = "use the returned fluent selector or query value"]
    pub(crate) fn suppress(mut self, policy: SuppressionPolicy) -> Self {
        self.suppression = policy;
        self
    }
    /// Suppress findings covered by scoped attribute `argument` on the finding range.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_scoped(self, argument: impl Into<TextInput>) -> Self {
        self.suppress(SuppressionPolicy::Scoped {
            argument: DirectiveArg::from(argument.into().0),
            scope: SuppressionScope::Finding,
        })
    }
    /// Suppress findings covered by scoped attribute `argument` on `binding`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_scoped_on(self, argument: impl Into<TextInput>, binding: NodeVar) -> Self {
        self.suppress(SuppressionPolicy::Scoped {
            argument: DirectiveArg::from(argument.into().0),
            scope: SuppressionScope::Binding(binding.capture_name()),
        })
    }
    /// Suppress findings matching pack-defined comment directives.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_comments(
        self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.suppress(build_comments_policy(rules, directive.into(), entry.into()))
    }
    /// Audit unused or duplicate comment directives.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_audit_comments(
        self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.suppress(build_audit_policy(rules, directive.into(), entry.into()))
    }
}

impl Query {
    /// Start a query matching one `Selector`, `CountSelector`, `CrossSelector`, or `Arm`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn of(arm: impl Into<Arm>) -> Self {
        Self::all([arm.into()])
    }
    /// Start a query matching any of `arms`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn all(arms: impl IntoIterator<Item = impl Into<Arm>>) -> Self {
        Self {
            matches: arms.into_iter().map(Into::into).collect(),
            exclusions: Vec::new(),
            suppression: SuppressionPolicy::None,
            scope: RuleScope::ContentHash,
        }
    }
    /// Subtract spans matched by single-file `selector`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn unless(mut self, selector: Selector) -> Self {
        self.exclusions.push(selector);
        self
    }
    /// Apply a default `SuppressionPolicy` to emitted arms without a per-arm policy.
    #[must_use = "use the returned fluent selector or query value"]
    pub(crate) fn suppress(mut self, policy: SuppressionPolicy) -> Self {
        self.suppression = policy;
        self
    }
    /// Apply a default scoped attribute suppression policy on the finding range.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_scoped(self, argument: impl Into<TextInput>) -> Self {
        self.suppress(SuppressionPolicy::Scoped {
            argument: DirectiveArg::from(argument.into().0),
            scope: SuppressionScope::Finding,
        })
    }
    /// Apply a default scoped attribute suppression policy on `binding`.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_scoped_on(self, argument: impl Into<TextInput>, binding: NodeVar) -> Self {
        self.suppress(SuppressionPolicy::Scoped {
            argument: DirectiveArg::from(argument.into().0),
            scope: SuppressionScope::Binding(binding.capture_name()),
        })
    }
    /// Apply a default comment-directive suppression policy.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_comments(
        self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.suppress(build_comments_policy(rules, directive.into(), entry.into()))
    }
    /// Apply a default comment-directive audit policy.
    #[must_use = "use the returned fluent selector or query value"]
    pub fn suppress_audit_comments(
        self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.suppress(build_audit_policy(rules, directive.into(), entry.into()))
    }
}
