//! Flat Starlark decoders for file filters, inline tests, paths, keys, extents, and suppressions.

use crate::constants;
use crate::decode::atoms::codec as atoms;
use crate::decode::atoms::schema::{
    DecodedFactProperty, DecodedFileFlagFilter, DecodedFlowOperator, DecodedOrderComparison,
    DecodedRegexPolarity, DecodedSetMembership, DecodedSyntaxProperty,
};
use crate::errors;
use crate::types::{OptionalValue, WireTag, WireText};
use ryo::query::{
    ContextPath, DirectiveArg, EmitBound, EmitExtent, FactInlineTest, FileFilter, FileTest,
    FlowSelectorSpec, FlowStepOperator, GlobPattern, KindName, LexicalTest, LineNumber,
    LiteralText, NodeTest, OperatorName, QueryCaptureName, QueryEdgeKeySpec, QueryFieldName,
    QueryRegex, SuppressionPolicy, SuppressionScope, WrapperBranchSpec, WrapperFieldSpec,
};
use ryo_bindings::BindingError;
use starlark::values::Value;
use starlark::values::dict::DictRef;

/// Decode a Stage-0 `FileFilter` dict (or return `FileFilter::any()` when absent).
pub(crate) fn decode_optional_file_filter(dict: &DictRef<'_>) -> Result<FileFilter, BindingError> {
    let val = match atoms::optional_field(dict, constants::KEY_FILES) {
        OptionalValue::Absent => return Ok(FileFilter::any()),
        OptionalValue::Present(val) => val,
    };
    let filter_dict = atoms::require_dict(val, constants::CTX_FILE_FILTER)?;
    atoms::expect_tag(
        &filter_dict,
        constants::TAG_FILE_FILTER,
        constants::CTX_FILE_FILTER,
    )?;
    let ctx = constants::CTX_FILE_FILTER;
    Ok(FileFilter {
        path_globs: atoms::decode_text_list::<GlobPattern>(
            atoms::field_value(&filter_dict, constants::KEY_PATH_GLOBS, ctx)?,
            ctx,
        )?,
        exclude_path_globs: atoms::decode_text_list::<GlobPattern>(
            atoms::field_value(&filter_dict, constants::KEY_EXCLUDE_PATH_GLOBS, ctx)?,
            ctx,
        )?,
        path_matches: atoms::decode_text_list::<QueryRegex>(
            atoms::field_value(&filter_dict, constants::KEY_PATH_MATCHES, ctx)?,
            ctx,
        )?,
        path_excludes: atoms::decode_text_list::<QueryRegex>(
            atoms::field_value(&filter_dict, constants::KEY_PATH_EXCLUDES, ctx)?,
            ctx,
        )?,
        path_prefixes: atoms::decode_text_list::<LiteralText>(
            atoms::field_value(&filter_dict, constants::KEY_PATH_PREFIXES, ctx)?,
            ctx,
        )?,
        path_suffixes: atoms::decode_text_list::<LiteralText>(
            atoms::field_value(&filter_dict, constants::KEY_PATH_SUFFIXES, ctx)?,
            ctx,
        )?,
        executable: DecodedFileFlagFilter::try_from(atoms::field_text(
            &filter_dict,
            constants::KEY_EXECUTABLE,
            ctx,
        )?)?
        .0,
        readable: DecodedFileFlagFilter::try_from(atoms::field_text(
            &filter_dict,
            constants::KEY_READABLE,
            ctx,
        )?)?
        .0,
        module_globs: atoms::decode_text_list::<GlobPattern>(
            atoms::field_value(&filter_dict, constants::KEY_MODULE_GLOBS, ctx)?,
            ctx,
        )?,
    })
}

/// Decode a `FactInlineTest` from a tagged Starlark dict.
pub(crate) fn decode_fact_inline_test(
    dict: &DictRef<'_>,
    tag: WireText<'_>,
) -> Result<FactInlineTest, BindingError> {
    let ctx = constants::CTX_FACT_INLINE;
    let property =
        DecodedSyntaxProperty::try_from(atoms::field_text(dict, constants::KEY_PROP, ctx)?)?.0;
    match WireTag(tag.0) {
        constants::TAG_FACT_TEXT => Ok(FactInlineTest::Text {
            property,
            comparison: DecodedOrderComparison::try_from(atoms::field_text(
                dict,
                constants::KEY_OP,
                ctx,
            )?)?
            .0,
            value: LiteralText::from(atoms::field_text(dict, constants::KEY_VALUE, ctx)?.0),
        }),
        constants::TAG_FACT_TEXT_SET => Ok(FactInlineTest::TextSet {
            property,
            membership: DecodedSetMembership::try_from(atoms::field_text(
                dict,
                constants::KEY_MEMBERSHIP,
                ctx,
            )?)?
            .0,
            values: atoms::decode_text_list::<LiteralText>(
                atoms::field_value(dict, constants::KEY_VALUES, ctx)?,
                ctx,
            )?,
        }),
        constants::TAG_FACT_NUM => Ok(FactInlineTest::Number {
            property,
            comparison: DecodedOrderComparison::try_from(atoms::field_text(
                dict,
                constants::KEY_OP,
                ctx,
            )?)?
            .0,
            value: atoms::field_int(dict, constants::KEY_VALUE, ctx)?,
        }),
        constants::TAG_FACT_PATTERN => Ok(FactInlineTest::Pattern {
            property,
            polarity: DecodedRegexPolarity::try_from(atoms::field_text(
                dict,
                constants::KEY_POLARITY,
                ctx,
            )?)?
            .0,
            pattern: QueryRegex::from(atoms::field_text(dict, constants::KEY_PATTERN, ctx)?.0),
        }),
        _ => Err(errors::unexpected_text(ctx, tag)),
    }
}

/// Decode a single `NodeTest` dict.
pub(crate) fn decode_node_test(val: Value<'_>) -> Result<NodeTest, BindingError> {
    let ctx = constants::CTX_NODE_TEST;
    let dict = atoms::require_dict(val, ctx)?;
    let tag = atoms::require_tag(&dict, ctx)?;
    match WireTag(tag.0) {
        constants::TAG_TEST_TAG => Ok(NodeTest::Tag(atoms::decode_text_list::<KindName>(
            atoms::field_value(&dict, constants::KEY_VALUES, ctx)?,
            ctx,
        )?)),
        constants::TAG_TEST_OP => Ok(NodeTest::Op(atoms::decode_text_list::<OperatorName>(
            atoms::field_value(&dict, constants::KEY_VALUES, ctx)?,
            ctx,
        )?)),
        constants::TAG_TEST_EXCLUDE_OP => Ok(NodeTest::ExcludeOp(atoms::decode_text_list::<
            OperatorName,
        >(
            atoms::field_value(&dict, constants::KEY_VALUES, ctx)?,
            ctx,
        )?)),
        constants::TAG_TEST_TEXT => Ok(NodeTest::Text(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_TEXT_IN => {
            Ok(NodeTest::TextIn(atoms::decode_text_list::<LiteralText>(
                atoms::field_value(&dict, constants::KEY_VALUES, ctx)?,
                ctx,
            )?))
        }
        constants::TAG_TEST_TEXT_NOT_IN => {
            Ok(NodeTest::TextNotIn(atoms::decode_text_list::<LiteralText>(
                atoms::field_value(&dict, constants::KEY_VALUES, ctx)?,
                ctx,
            )?))
        }
        constants::TAG_TEST_STARTS_WITH => Ok(NodeTest::StartsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_NOT_STARTS_WITH => Ok(NodeTest::NotStartsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_ENDS_WITH => Ok(NodeTest::EndsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_NOT_ENDS_WITH => Ok(NodeTest::NotEndsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_LINE => Ok(NodeTest::Line(LineNumber::from(usize::from(
            atoms::field_count(&dict, constants::KEY_VALUE, ctx)?,
        )))),
        constants::TAG_TEST_LINE_HEAD => Ok(NodeTest::LineHead),
        constants::TAG_FACT_TEXT
        | constants::TAG_FACT_TEXT_SET
        | constants::TAG_FACT_NUM
        | constants::TAG_FACT_PATTERN => decode_fact_inline_test(&dict, tag).map(NodeTest::Fact),
        constants::TAG_JOIN_TEST => Ok(NodeTest::Join {
            other: QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_OTHER, ctx)?.0),
            other_prop: DecodedFactProperty::try_from(atoms::field_text(
                &dict,
                constants::KEY_OTHER_PROP,
                ctx,
            )?)?
            .0,
            self_prop: DecodedFactProperty::try_from(atoms::field_text(
                &dict,
                constants::KEY_SELF_PROP,
                ctx,
            )?)?
            .0,
            comparison: DecodedOrderComparison::try_from(atoms::field_text(
                &dict,
                constants::KEY_OP,
                ctx,
            )?)?
            .0,
        }),
        _ => Err(errors::unexpected_text(ctx, tag)),
    }
}

/// Decode a Starlark list of `NodeTest` dicts.
pub(crate) fn decode_node_tests(val: Value<'_>) -> Result<Vec<NodeTest>, BindingError> {
    let list = atoms::require_list(val, constants::CTX_NODE_TESTS)?;
    list.content()
        .iter()
        .map(|&item| decode_node_test(item))
        .collect()
}

/// Decode a single `LexicalTest` dict.
pub(crate) fn decode_lexical_test(val: Value<'_>) -> Result<LexicalTest, BindingError> {
    let ctx = constants::CTX_LEXICAL_TEST;
    let dict = atoms::require_dict(val, ctx)?;
    let tag = atoms::require_tag(&dict, ctx)?;
    match WireTag(tag.0) {
        constants::TAG_TEST_TEXT => Ok(LexicalTest::Text(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_TEXT_IN => {
            Ok(LexicalTest::TextIn(atoms::decode_text_list::<LiteralText>(
                atoms::field_value(&dict, constants::KEY_VALUES, ctx)?,
                ctx,
            )?))
        }
        constants::TAG_TEST_TEXT_NOT_IN => Ok(LexicalTest::TextNotIn(atoms::decode_text_list::<
            LiteralText,
        >(
            atoms::field_value(&dict, constants::KEY_VALUES, ctx)?,
            ctx,
        )?)),
        constants::TAG_TEST_STARTS_WITH => Ok(LexicalTest::StartsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_NOT_STARTS_WITH => Ok(LexicalTest::NotStartsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_ENDS_WITH => Ok(LexicalTest::EndsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_NOT_ENDS_WITH => Ok(LexicalTest::NotEndsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_LINE => Ok(LexicalTest::Line(LineNumber::from(usize::from(
            atoms::field_count(&dict, constants::KEY_VALUE, ctx)?,
        )))),
        constants::TAG_TEST_LINE_HEAD => Ok(LexicalTest::LineHead),
        constants::TAG_TEST_MATCHES => Ok(LexicalTest::Matches(QueryRegex::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_EXCLUDES => Ok(LexicalTest::Excludes(QueryRegex::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_CAPTURE => Ok(LexicalTest::Capture(QueryRegex::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_FACT_TEXT
        | constants::TAG_FACT_TEXT_SET
        | constants::TAG_FACT_NUM
        | constants::TAG_FACT_PATTERN => decode_fact_inline_test(&dict, tag).map(LexicalTest::Fact),
        constants::TAG_JOIN_TEST => Ok(LexicalTest::Join {
            other: QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_OTHER, ctx)?.0),
            other_prop: DecodedFactProperty::try_from(atoms::field_text(
                &dict,
                constants::KEY_OTHER_PROP,
                ctx,
            )?)?
            .0,
            self_prop: DecodedFactProperty::try_from(atoms::field_text(
                &dict,
                constants::KEY_SELF_PROP,
                ctx,
            )?)?
            .0,
            comparison: DecodedOrderComparison::try_from(atoms::field_text(
                &dict,
                constants::KEY_OP,
                ctx,
            )?)?
            .0,
        }),
        _ => Err(errors::unexpected_text(ctx, tag)),
    }
}

/// Decode a Starlark list of `LexicalTest` dicts.
pub(crate) fn decode_lexical_tests(val: Value<'_>) -> Result<Vec<LexicalTest>, BindingError> {
    let list = atoms::require_list(val, constants::CTX_LEXICAL_TESTS)?;
    list.content()
        .iter()
        .map(|&item| decode_lexical_test(item))
        .collect()
}

/// Decode a single `FileTest` dict.
pub(crate) fn decode_file_test(val: Value<'_>) -> Result<FileTest, BindingError> {
    let ctx = constants::CTX_FILE_TEST;
    let dict = atoms::require_dict(val, ctx)?;
    let tag = atoms::require_tag(&dict, ctx)?;
    match WireTag(tag.0) {
        constants::TAG_TEST_TEXT => Ok(FileTest::Text(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_TEXT_IN => {
            Ok(FileTest::TextIn(atoms::decode_text_list::<LiteralText>(
                atoms::field_value(&dict, constants::KEY_VALUES, ctx)?,
                ctx,
            )?))
        }
        constants::TAG_TEST_TEXT_NOT_IN => {
            Ok(FileTest::TextNotIn(atoms::decode_text_list::<LiteralText>(
                atoms::field_value(&dict, constants::KEY_VALUES, ctx)?,
                ctx,
            )?))
        }
        constants::TAG_TEST_STARTS_WITH => Ok(FileTest::StartsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_NOT_STARTS_WITH => Ok(FileTest::NotStartsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_ENDS_WITH => Ok(FileTest::EndsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_NOT_ENDS_WITH => Ok(FileTest::NotEndsWith(LiteralText::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_MATCHES => Ok(FileTest::Matches(QueryRegex::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_EXCLUDES => Ok(FileTest::Excludes(QueryRegex::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        constants::TAG_TEST_CAPTURE => Ok(FileTest::Capture(QueryRegex::from(
            atoms::field_text(&dict, constants::KEY_VALUE, ctx)?.0,
        ))),
        _ => Err(errors::unexpected_text(ctx, tag)),
    }
}

/// Decode a Starlark list of `FileTest` dicts.
pub(crate) fn decode_file_tests(val: Value<'_>) -> Result<Vec<FileTest>, BindingError> {
    let list = atoms::require_list(val, constants::CTX_FILE_TESTS)?;
    list.content()
        .iter()
        .map(|&item| decode_file_test(item))
        .collect()
}

/// Decode one `WrapperBranchSpec` dict.
pub(crate) fn decode_wrapper_branch(val: Value<'_>) -> Result<WrapperBranchSpec, BindingError> {
    let ctx = constants::CTX_WRAPPER_BRANCH;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_WRAPPER_BRANCH, ctx)?;
    let wrapper_kind = KindName::from(atoms::field_text(&dict, constants::KEY_KIND, ctx)?.0);
    let wrapper_field = match atoms::optional_field(&dict, constants::KEY_FIELD) {
        OptionalValue::Absent => WrapperFieldSpec::Any,
        OptionalValue::Present(field_val) => {
            WrapperFieldSpec::Field(QueryFieldName::from(atoms::require_text(field_val, ctx)?.0))
        }
    };
    let wrapper_tests = decode_node_tests(atoms::field_value(&dict, constants::KEY_TESTS, ctx)?)?;
    Ok(WrapperBranchSpec {
        wrapper_kind,
        wrapper_field,
        wrapper_tests,
    })
}

/// Decode an edge's `ContextPath` modifier (`Direct`, `Through`, `ThroughAny`, or `Outside`).
pub(crate) fn decode_context_path(dict: &DictRef<'_>) -> Result<ContextPath, BindingError> {
    let through_val = atoms::optional_field(dict, constants::KEY_THROUGH);
    let through_any_val = atoms::optional_field(dict, constants::KEY_THROUGH_ANY);
    let outside_val = atoms::optional_field(dict, constants::KEY_OUTSIDE);
    match (through_val, through_any_val, outside_val) {
        (OptionalValue::Absent, OptionalValue::Absent, OptionalValue::Absent) => {
            Ok(ContextPath::Direct)
        }
        (OptionalValue::Present(val), OptionalValue::Absent, OptionalValue::Absent) => {
            let ctx = constants::CTX_THROUGH;
            let td = atoms::require_dict(val, ctx)?;
            atoms::expect_tag(&td, constants::TAG_PATH_THROUGH, ctx)?;
            Ok(ContextPath::Through {
                wrapper_kind: KindName::from(
                    atoms::field_text(&td, constants::KEY_WRAPPER_KIND, ctx)?.0,
                ),
                field: QueryFieldName::from(atoms::field_text(&td, constants::KEY_FIELD, ctx)?.0),
            })
        }
        (OptionalValue::Absent, OptionalValue::Present(val), OptionalValue::Absent) => {
            let list = atoms::require_list(val, constants::CTX_THROUGH_ANY)?;
            let branches = list
                .content()
                .iter()
                .map(|&item| decode_wrapper_branch(item))
                .collect::<Result<Vec<WrapperBranchSpec>, BindingError>>()?;
            Ok(ContextPath::ThroughAny(branches))
        }
        (OptionalValue::Absent, OptionalValue::Absent, OptionalValue::Present(val)) => {
            let ctx = constants::CTX_OUTSIDE;
            if let Some(single) = val.unpack_str() {
                return Ok(ContextPath::Outside(vec![KindName::from(single)]));
            }
            if let Some(outside_dict) = DictRef::from_value(val) {
                atoms::expect_tag(&outside_dict, constants::TAG_OUTSIDE, ctx)?;
                let kinds = atoms::decode_text_list::<KindName>(
                    atoms::field_value(&outside_dict, constants::KEY_KINDS, ctx)?,
                    ctx,
                )?;
                return Ok(ContextPath::Outside(kinds));
            }
            let kinds = atoms::decode_text_list::<KindName>(val, ctx)?;
            Ok(ContextPath::Outside(kinds))
        }
        _ => Err(errors::invalid_export(constants::ERR_CONFLICTING_EDGE_PATH)),
    }
}

/// Decode an optional `QueryEdgeKeySpec` from an edge dict.
pub(crate) fn decode_edge_key(dict: &DictRef<'_>) -> Result<QueryEdgeKeySpec, BindingError> {
    let val = match atoms::optional_field(dict, constants::KEY_KEY) {
        OptionalValue::Absent => return Ok(QueryEdgeKeySpec::Auto),
        OptionalValue::Present(val) => val,
    };
    let ctx = constants::CTX_KEY_BY;
    let kd = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&kd, constants::TAG_KEY_BY, ctx)?;
    Ok(QueryEdgeKeySpec::By {
        sibling: QueryCaptureName::from(atoms::field_text(&kd, constants::KEY_SIBLING, ctx)?.0),
        owner: QueryCaptureName::from(atoms::field_text(&kd, constants::KEY_OWNER, ctx)?.0),
        property: DecodedFactProperty::try_from(atoms::field_text(&kd, constants::KEY_PROP, ctx)?)?
            .0,
    })
}

/// Decode one `FlowStepOperator` dict.
pub(crate) fn decode_flow_step_operator(val: Value<'_>) -> Result<FlowStepOperator, BindingError> {
    let ctx = constants::CTX_FLOW_STEP_OP;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_FLOW_STEP_OP, ctx)?;
    let step_index = atoms::field_count(&dict, constants::KEY_STEP_INDEX, ctx)?;
    let operator =
        DecodedFlowOperator::try_from(atoms::field_text(&dict, constants::KEY_OPERATOR, ctx)?)?.0;
    Ok(FlowStepOperator {
        step_index,
        operator,
    })
}

/// Decode one `FlowSelectorSpec` dict.
pub(crate) fn decode_flow_selector(val: Value<'_>) -> Result<FlowSelectorSpec, BindingError> {
    let ctx = constants::CTX_FLOW_SELECTOR;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_FLOW_SELECTOR, ctx)?;
    let selector_kinds = atoms::decode_text_list::<KindName>(
        atoms::field_value(&dict, constants::KEY_KINDS, ctx)?,
        ctx,
    )?;
    let op_list = atoms::require_list(
        atoms::field_value(&dict, constants::KEY_OPERATORS, ctx)?,
        ctx,
    )?;
    let selector_operators = op_list
        .content()
        .iter()
        .map(|&item| decode_flow_step_operator(item))
        .collect::<Result<Vec<FlowStepOperator>, BindingError>>()?;
    let selector_mode =
        atoms::decode_flow_selection(atoms::field_value(&dict, constants::KEY_SELECTION, ctx)?)?;
    Ok(FlowSelectorSpec {
        selector_kinds,
        selector_operators,
        selector_mode,
    })
}

/// Decode one `EmitBound` dict.
pub(crate) fn decode_emit_bound(val: Value<'_>) -> Result<EmitBound, BindingError> {
    let ctx = constants::CTX_EMIT_BOUND;
    let dict = atoms::require_dict(val, ctx)?;
    let tag = atoms::require_tag(&dict, ctx)?;
    let capture = QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_CAPTURE, ctx)?.0);
    match WireTag(tag.0) {
        constants::TAG_BOUND_START => Ok(EmitBound::Start(capture)),
        constants::TAG_BOUND_END => Ok(EmitBound::End(capture)),
        constants::TAG_BOUND_LINE_START => Ok(EmitBound::LineStart(capture)),
        constants::TAG_BOUND_NEXT_LINE => Ok(EmitBound::NextLine(capture)),
        _ => Err(errors::unexpected_text(ctx, tag)),
    }
}

/// Decode an `EmitExtent` from a string spelling or tagged dict.
pub(crate) fn decode_emit_extent(val: Value<'_>) -> Result<EmitExtent, BindingError> {
    let ctx = constants::CTX_EMIT_EXTENT;
    if let Some(spelling) = val.unpack_str() {
        return match spelling {
            constants::SPELL_PRIMARY => Ok(EmitExtent::Primary),
            constants::SPELL_FIRST => Ok(EmitExtent::First),
            constants::SPELL_LINE => Ok(EmitExtent::Line),
            _ => Err(errors::unexpected_text(ctx, WireText(spelling))),
        };
    }
    let dict = atoms::require_dict(val, ctx)?;
    let tag = atoms::require_tag(&dict, ctx)?;
    match WireTag(tag.0) {
        constants::TAG_EXTENT_SPAN => Ok(EmitExtent::Span(QueryCaptureName::from(
            atoms::field_text(&dict, constants::KEY_OTHER, ctx)?.0,
        ))),
        constants::TAG_EXTENT_KEYED => Ok(EmitExtent::Keyed(QueryCaptureName::from(
            atoms::field_text(&dict, constants::KEY_KEY, ctx)?.0,
        ))),
        constants::TAG_EXTENT_BOUNDS => Ok(EmitExtent::Bounds(
            decode_emit_bound(atoms::field_value(&dict, constants::KEY_START, ctx)?)?,
            decode_emit_bound(atoms::field_value(&dict, constants::KEY_END, ctx)?)?,
        )),
        _ => Err(errors::unexpected_text(ctx, tag)),
    }
}

/// Decode an optional `SuppressionPolicy` field from an emit arm or extract clause dict.
pub(crate) fn decode_optional_suppression(
    dict: &DictRef<'_>,
) -> Result<SuppressionPolicy, BindingError> {
    let val = match atoms::optional_field(dict, constants::KEY_SUPPRESS) {
        OptionalValue::Absent => return Ok(SuppressionPolicy::None),
        OptionalValue::Present(val) => val,
    };
    let ctx = constants::CTX_SUPPRESSION;
    let sd = atoms::require_dict(val, ctx)?;
    let tag = atoms::require_tag(&sd, ctx)?;
    match WireTag(tag.0) {
        constants::TAG_SUPPRESS_SCOPED => {
            let argument = DirectiveArg::from(atoms::field_text(&sd, constants::KEY_ARG, ctx)?.0);
            let scope_val = atoms::field_value(&sd, constants::KEY_SCOPE, ctx)?;
            let scope = if let Some(spelling) = scope_val.unpack_str() {
                if spelling == constants::SPELL_FINDING {
                    SuppressionScope::Finding
                } else {
                    return Err(errors::unexpected_text(
                        constants::CTX_SUPPRESSION_SCOPE,
                        WireText(spelling),
                    ));
                }
            } else {
                let scope_dict = atoms::require_dict(scope_val, constants::CTX_SUPPRESSION_SCOPE)?;
                atoms::expect_tag(
                    &scope_dict,
                    constants::TAG_SUPPRESS_BINDING,
                    constants::CTX_SUPPRESSION_SCOPE,
                )?;
                SuppressionScope::Binding(QueryCaptureName::from(
                    atoms::field_text(
                        &scope_dict,
                        constants::KEY_CAPTURE,
                        constants::CTX_SUPPRESSION_SCOPE,
                    )?
                    .0,
                ))
            };
            Ok(SuppressionPolicy::Scoped { argument, scope })
        }
        constants::TAG_SUPPRESS_COMMENTS => Ok(SuppressionPolicy::Comments {
            rules: atoms::decode_text_list::<LiteralText>(
                atoms::field_value(&sd, constants::KEY_RULES, ctx)?,
                ctx,
            )?,
            directive: QueryRegex::from(atoms::field_text(&sd, constants::KEY_DIRECTIVE, ctx)?.0),
            entry: QueryRegex::from(atoms::field_text(&sd, constants::KEY_ENTRY, ctx)?.0),
        }),
        constants::TAG_AUDIT_COMMENTS => Ok(SuppressionPolicy::AuditComments {
            rules: atoms::decode_text_list::<LiteralText>(
                atoms::field_value(&sd, constants::KEY_RULES, ctx)?,
                ctx,
            )?,
            directive: QueryRegex::from(atoms::field_text(&sd, constants::KEY_DIRECTIVE, ctx)?.0),
            entry: QueryRegex::from(atoms::field_text(&sd, constants::KEY_ENTRY, ctx)?.0),
        }),
        _ => Err(errors::unexpected_text(ctx, tag)),
    }
}
