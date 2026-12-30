//! Low-level Starlark value extractors and closed structural readers using named domain types.

use crate::constants;
use crate::errors;
use crate::types::{ContextLabel, DictKey, OptionalValue, WireTag, WireText};
use ryo::query::{
    CaptureBinding, ContextAxis, EdgeSeal, FlowSelection, KindName, KindSelection, LineScope,
    LiteralText, QueryCaptureName, QueryFieldName, QueryInt, QueryRepeatCount,
};
use ryo_bindings::BindingError;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::{UnpackValue as _, Value};

/// Downcast a Starlark value into a dict reference or fail closed.
pub(crate) fn require_dict(val: Value<'_>, ctx: ContextLabel) -> Result<DictRef<'_>, BindingError> {
    match DictRef::from_value(val) {
        Some(dict) => Ok(dict),
        None => Err(errors::expected_type(ctx, constants::KEY_TAG.0)),
    }
}

/// Downcast a Starlark value into a list reference or fail closed.
pub(crate) fn require_list(
    val: Value<'_>,
    ctx: ContextLabel,
) -> Result<&ListRef<'_>, BindingError> {
    match ListRef::from_value(val) {
        Some(list) => Ok(list),
        None => Err(errors::expected_type(ctx, constants::KEY_ITEMS.0)),
    }
}

/// Unpack a Starlark string value into a typed `WireText` or fail closed.
pub(crate) fn require_text(
    val: Value<'_>,
    ctx: ContextLabel,
) -> Result<WireText<'_>, BindingError> {
    match val.unpack_str() {
        Some(text) => Ok(WireText(text)),
        None => Err(errors::expected_type(ctx, constants::KEY_VALUE.0)),
    }
}

/// Unpack a signed 64-bit integer from a Starlark value into `QueryInt` or fail closed.
pub(crate) fn require_int(val: Value<'_>, ctx: ContextLabel) -> Result<QueryInt, BindingError> {
    match i64::unpack_value(val) {
        Ok(Some(num)) => Ok(QueryInt::from(num)),
        Ok(None) | Err(_) => Err(errors::expected_type(ctx, constants::KEY_N.0)),
    }
}

/// Unpack a non-negative integer from a Starlark value into `QueryRepeatCount` or fail closed.
pub(crate) fn require_count(
    val: Value<'_>,
    ctx: ContextLabel,
) -> Result<QueryRepeatCount, BindingError> {
    let raw = i64::from(require_int(val, ctx)?);
    match usize::try_from(raw) {
        Ok(count) => Ok(QueryRepeatCount::from(count)),
        Err(_) => Err(errors::expected_type(ctx, constants::KEY_N.0)),
    }
}

/// Read an optional dict entry, mapping missing keys and Starlark `None` to `OptionalValue::Absent`.
pub(crate) fn optional_field<'v>(dict: &DictRef<'v>, key: DictKey) -> OptionalValue<'v> {
    match dict.get_str(key.0) {
        Some(val) if !val.is_none() => OptionalValue::Present(val),
        Some(_) | None => OptionalValue::Absent,
    }
}

/// Read a required non-`None` dict entry or fail closed.
pub(crate) fn field_value<'v>(
    dict: &DictRef<'v>,
    key: DictKey,
    ctx: ContextLabel,
) -> Result<Value<'v>, BindingError> {
    match optional_field(dict, key) {
        OptionalValue::Present(val) => Ok(val),
        OptionalValue::Absent => Err(errors::missing_key(ctx, key)),
    }
}

/// Read a required string field from a Starlark dict.
pub(crate) fn field_text<'v>(
    dict: &DictRef<'v>,
    key: DictKey,
    ctx: ContextLabel,
) -> Result<WireText<'v>, BindingError> {
    let val = field_value(dict, key, ctx)?;
    require_text(val, ctx)
}

/// Read a required signed 64-bit integer field from a Starlark dict.
pub(crate) fn field_int(
    dict: &DictRef<'_>,
    key: DictKey,
    ctx: ContextLabel,
) -> Result<QueryInt, BindingError> {
    let val = field_value(dict, key, ctx)?;
    require_int(val, ctx)
}

/// Read a required non-negative count field from a Starlark dict.
pub(crate) fn field_count(
    dict: &DictRef<'_>,
    key: DictKey,
    ctx: ContextLabel,
) -> Result<QueryRepeatCount, BindingError> {
    let val = field_value(dict, key, ctx)?;
    require_count(val, ctx)
}

/// Read the required `_t` discriminator string from a Starlark dict.
pub(crate) fn require_tag<'v>(
    dict: &DictRef<'v>,
    ctx: ContextLabel,
) -> Result<WireText<'v>, BindingError> {
    field_text(dict, constants::KEY_TAG, ctx)
}

/// Verify that a Starlark dict carries the exact expected `_t` discriminator tag.
pub(crate) fn expect_tag(
    dict: &DictRef<'_>,
    expected: WireTag<'_>,
    ctx: ContextLabel,
) -> Result<(), BindingError> {
    let found = require_tag(dict, ctx)?;
    if found.0 == expected.0 {
        Ok(())
    } else {
        Err(errors::unexpected_text(ctx, found))
    }
}

/// Decode a Starlark list of strings into a typed `Vec<T>`.
pub(crate) fn decode_text_list<'v, T>(
    val: Value<'v>,
    ctx: ContextLabel,
) -> Result<Vec<T>, BindingError>
where
    T: From<&'v str>,
{
    let list = require_list(val, ctx)?;
    list.content()
        .iter()
        .map(|&item| require_text(item, ctx).map(|text| T::from(text.0)))
        .collect()
}

/// Decode a Starlark list of signed 64-bit integers into `Vec<QueryInt>`.
pub(crate) fn decode_int_list(
    val: Value<'_>,
    ctx: ContextLabel,
) -> Result<Vec<QueryInt>, BindingError> {
    let list = require_list(val, ctx)?;
    list.content()
        .iter()
        .map(|&item| require_int(item, ctx))
        .collect()
}

/// Decode a Starlark list of string lists into `Vec<Vec<LiteralText>>`.
pub(crate) fn decode_tuple_set(
    val: Value<'_>,
    ctx: ContextLabel,
) -> Result<Vec<Vec<LiteralText>>, BindingError> {
    let rows = require_list(val, ctx)?;
    rows.content()
        .iter()
        .map(|&row| decode_text_list(row, ctx))
        .collect()
}

/// Decode an optional capture handle field into `CaptureBinding`.
pub(crate) fn decode_capture_binding(
    dict: &DictRef<'_>,
    ctx: ContextLabel,
) -> Result<CaptureBinding, BindingError> {
    match optional_field(dict, constants::KEY_BIND) {
        OptionalValue::Absent => Ok(CaptureBinding::Anonymous),
        OptionalValue::Present(val) => {
            let name = require_text(val, ctx)?;
            Ok(CaptureBinding::Named(QueryCaptureName::from(name.0)))
        }
    }
}

/// Decode a `KindSelection` from a prelude-normalized dict.
pub(crate) fn decode_kind_selection(
    val: Value<'_>,
    ctx: ContextLabel,
) -> Result<KindSelection, BindingError> {
    let dict = require_dict(val, ctx)?;
    let tag = require_tag(&dict, ctx)?;
    match WireTag(tag.0) {
        constants::TAG_KIND_ANY => Ok(KindSelection::Any),
        constants::TAG_KIND_ONLY => {
            let kinds =
                decode_text_list::<KindName>(field_value(&dict, constants::KEY_KINDS, ctx)?, ctx)?;
            Ok(KindSelection::Only(kinds))
        }
        constants::TAG_KIND_EXCEPT => {
            let kinds =
                decode_text_list::<KindName>(field_value(&dict, constants::KEY_KINDS, ctx)?, ctx)?;
            Ok(KindSelection::Except(kinds))
        }
        _ => Err(errors::unexpected_text(ctx, tag)),
    }
}

/// Decode an `EdgeSeal` from a string spelling or tagged count/`more_than` dict.
pub(crate) fn decode_edge_seal(val: Value<'_>) -> Result<EdgeSeal, BindingError> {
    if let Some(spelling) = val.unpack_str() {
        return match spelling {
            constants::SPELL_EXISTS => Ok(EdgeSeal::Exists),
            constants::SPELL_ABSENT => Ok(EdgeSeal::Absent),
            constants::SPELL_FIRST => Ok(EdgeSeal::First),
            constants::SPELL_LAST => Ok(EdgeSeal::Last),
            _ => Err(errors::unexpected_text(
                constants::CTX_EDGE_SEAL,
                WireText(spelling),
            )),
        };
    }
    let dict = require_dict(val, constants::CTX_EDGE_SEAL)?;
    let tag = require_tag(&dict, constants::CTX_EDGE_SEAL)?;
    match WireTag(tag.0) {
        constants::TAG_SEAL_COUNT => Ok(EdgeSeal::Count(field_count(
            &dict,
            constants::KEY_N,
            constants::CTX_EDGE_SEAL,
        )?)),
        constants::TAG_SEAL_MORE_THAN => Ok(EdgeSeal::MoreThan(field_count(
            &dict,
            constants::KEY_N,
            constants::CTX_EDGE_SEAL,
        )?)),
        _ => Err(errors::unexpected_text(constants::CTX_EDGE_SEAL, tag)),
    }
}

/// Decode a `ContextAxis` from an edge dict (`axis` + optional `field`).
pub(crate) fn decode_context_axis(dict: &DictRef<'_>) -> Result<ContextAxis, BindingError> {
    let axis = field_text(dict, constants::KEY_AXIS, constants::CTX_EDGE_AXIS)?;
    match axis.0 {
        constants::AXIS_FIELD => {
            let name = field_text(dict, constants::KEY_FIELD, constants::CTX_EDGE_AXIS)?;
            Ok(ContextAxis::Field(QueryFieldName::from(name.0)))
        }
        constants::AXIS_CHILD => Ok(ContextAxis::Child),
        constants::AXIS_CONTAINS => Ok(ContextAxis::Contains),
        constants::AXIS_PARENT => Ok(ContextAxis::Parent),
        constants::AXIS_NEAREST => Ok(ContextAxis::Nearest),
        constants::AXIS_ANCESTOR => Ok(ContextAxis::Ancestor),
        constants::AXIS_AFTER => Ok(ContextAxis::After),
        constants::AXIS_BEFORE => Ok(ContextAxis::Before),
        constants::AXIS_PREV => Ok(ContextAxis::Prev),
        constants::AXIS_NEXT => Ok(ContextAxis::Next),
        constants::AXIS_PRIOR => Ok(ContextAxis::Prior),
        constants::AXIS_LEADING => Ok(ContextAxis::Leading),
        constants::AXIS_DECLARATION => Ok(ContextAxis::Declaration),
        constants::AXIS_SHADOWED => Ok(ContextAxis::Shadowed),
        _ => Err(errors::unexpected_text(constants::CTX_EDGE_AXIS, axis)),
    }
}

/// Decode a `LineScope` from a `line_anchor` dict's optional `scope` field.
pub(crate) fn decode_line_scope(dict: &DictRef<'_>) -> Result<LineScope, BindingError> {
    match optional_field(dict, constants::KEY_SCOPE) {
        OptionalValue::Absent => Ok(LineScope::Any),
        OptionalValue::Present(val) => {
            let scope_dict = require_dict(val, constants::CTX_LINE_SCOPE)?;
            let tag = require_tag(&scope_dict, constants::CTX_LINE_SCOPE)?;
            let kinds = decode_text_list::<KindName>(
                field_value(&scope_dict, constants::KEY_KINDS, constants::CTX_LINE_SCOPE)?,
                constants::CTX_LINE_SCOPE,
            )?;
            match WireTag(tag.0) {
                constants::TAG_OUTSIDE => Ok(LineScope::Outside(kinds)),
                constants::TAG_INSIDE => Ok(LineScope::Inside(kinds)),
                _ => Err(errors::unexpected_text(constants::CTX_LINE_SCOPE, tag)),
            }
        }
    }
}

/// Decode a `FlowSelection` from `"all"` or a zero-based integer position.
pub(crate) fn decode_flow_selection(val: Value<'_>) -> Result<FlowSelection, BindingError> {
    if let Some(spelling) = val.unpack_str() {
        if spelling == constants::SPELL_ALL {
            return Ok(FlowSelection::All);
        }
        return Err(errors::unexpected_text(
            constants::CTX_FLOW_SELECTION,
            WireText(spelling),
        ));
    }
    let index = require_count(val, constants::CTX_FLOW_SELECTION)?;
    Ok(FlowSelection::At(index))
}
