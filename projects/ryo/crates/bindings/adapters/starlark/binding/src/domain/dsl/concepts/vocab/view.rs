//! Pure view resolving closed Ryo SDK properties, operators, and flow enums.

use super::super::super::errors::DslError;
use super::super::ir_ids::types::StarAttr;
use super::super::ir_ops::view::FaultView;
use super::constants as vocab_const;
use super::types::{AttrProp, ScalarDomainKind, StarFlowOccurrence, VocabLookup};
use ryo::query::select::{FlowOperator, Property, SyntaxProperty};

/// Pure immutable view resolving a borrowed identifier against Ryo SDK vocabulary tables.
#[derive(Clone, Copy)]
pub(crate) struct VocabView<'a>(pub(crate) StarAttr<'a>);

/// Pure immutable view classifying the scalar domain of a `SyntaxProperty`.
#[derive(Clone, Copy)]
pub(crate) struct SyntaxDomainView(pub(crate) SyntaxProperty);

impl VocabView<'_> {
    /// Resolve a `snake_case` provider `SyntaxProperty` name.
    pub(crate) fn lookup_syntax_property(self) -> VocabLookup<SyntaxProperty> {
        match vocab_const::SYNTAX_PROPS
            .iter()
            .find(|&&(key, _)| key == self.0.0)
        {
            Some(&(_, prop)) => VocabLookup::Found(prop),
            None => VocabLookup::Unknown,
        }
    }

    /// Parse a `SyntaxProperty` name or return a `DslError`.
    pub(crate) fn parse_syntax_property(self) -> Result<SyntaxProperty, DslError> {
        match self.lookup_syntax_property() {
            VocabLookup::Found(prop) => Ok(prop),
            VocabLookup::Unknown => {
                Err(FaultView(StarAttr(vocab_const::ERR_UNKNOWN_SYNTAX_PROP)).with_detail(self.0))
            }
        }
    }

    /// Resolve a built-in or provider [`Property`] name.
    pub(crate) fn lookup_fact_property(self) -> VocabLookup<Property> {
        if let Some(&(_, prop)) = vocab_const::BUILTIN_FACT_PROPS
            .iter()
            .find(|&&(key, _)| key == self.0.0)
        {
            return VocabLookup::Found(prop);
        }
        match self.lookup_syntax_property() {
            VocabLookup::Found(syntax) => VocabLookup::Found(Property::Fact(syntax)),
            VocabLookup::Unknown => VocabLookup::Unknown,
        }
    }

    /// Parse a [`Property`] name or return a `DslError`.
    pub(crate) fn parse_fact_property(self) -> Result<Property, DslError> {
        match self.lookup_fact_property() {
            VocabLookup::Found(prop) => Ok(prop),
            VocabLookup::Unknown => {
                Err(FaultView(StarAttr(vocab_const::ERR_UNKNOWN_PROP)).with_detail(self.0))
            }
        }
    }

    /// Validate that `self.0` names a known [`Property`] without returning a value.
    pub(crate) fn check_fact_property(self) -> Result<(), DslError> {
        match self.lookup_fact_property() {
            VocabLookup::Found(_) => Ok(()),
            VocabLookup::Unknown => {
                Err(FaultView(StarAttr(vocab_const::ERR_UNKNOWN_PROP)).with_detail(self.0))
            }
        }
    }

    /// Resolve an attribute name accessed on a `Selector` or `Branch` handle.
    pub(crate) fn lookup_attr_prop(self) -> VocabLookup<AttrProp> {
        if let Some(&(_, bound)) = vocab_const::BOUND_PROPS
            .iter()
            .find(|&&(key, _)| key == self.0.0)
        {
            return VocabLookup::Found(AttrProp::Bound(bound));
        }
        match self.lookup_fact_property() {
            VocabLookup::Found(prop) => VocabLookup::Found(AttrProp::Fact(prop)),
            VocabLookup::Unknown => VocabLookup::Unknown,
        }
    }

    /// Parse a closed `FlowOperator` spelling.
    pub(crate) fn parse_flow_operator(self) -> Result<FlowOperator, DslError> {
        match vocab_const::FLOW_OPERATORS
            .iter()
            .find(|&&(key, _)| key == self.0.0)
        {
            Some(&(_, op)) => Ok(op),
            None => Err(FaultView(StarAttr(vocab_const::ERR_UNKNOWN_FLOW_OP)).with_detail(self.0)),
        }
    }

    /// Parse a closed [`StarFlowOccurrence`] spelling.
    pub(crate) fn parse_flow_occurrence(self) -> Result<StarFlowOccurrence, DslError> {
        match vocab_const::FLOW_OCCURRENCES
            .iter()
            .find(|&&(key, _)| key == self.0.0)
        {
            Some(&(_, occ)) => Ok(occ),
            None => Err(FaultView(StarAttr(vocab_const::ERR_UNKNOWN_FLOW_OCC)).with_detail(self.0)),
        }
    }
}

impl SyntaxDomainView {
    /// Classify the scalar domain of `self.0`.
    pub(crate) const fn domain(self) -> ScalarDomainKind {
        match self.0 {
            SyntaxProperty::ExpressionKey => ScalarDomainKind::Expression,
            SyntaxProperty::NumericOrder
            | SyntaxProperty::ConstantKey
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::PatternClass
            | SyntaxProperty::DecorationArguments => ScalarDomainKind::Text,
            SyntaxProperty::ExpressionPure
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::NumericExact
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::ScopeId
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::FlowPath => ScalarDomainKind::Number,
        }
    }
}
