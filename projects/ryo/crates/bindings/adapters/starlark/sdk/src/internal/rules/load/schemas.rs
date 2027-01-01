//! Boundary schema translations between `ryo_binding_starlark::rules` and `ryo_bindings::binding`.

use crate::public::rules::errors::Error;
use crate::public::rules::types::{Entry, ErrorDetail, ParamKey, ParamValue, Request};
use core::mem;
use instrumentation::PointName;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{
    ParamKey as CoreParamKey, ParamNumber as CoreParamNumber, ParamText as CoreParamText,
    ParamValue as CoreParamValue, Request as CoreRequest, ScriptEntry as CoreEntry,
    ScriptFile as CoreScriptPath, Source as CoreSource,
};
use std::collections::BTreeMap;
use std::collections::btree_map::IntoIter as BTreeMapIntoIter;
use std::vec::IntoIter as VecIntoIter;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Closed measurement-point schema emitted around one public `rules.load` call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoadPointSchema {
    /// Measured execution of `Client::load`.
    Load,
}

impl From<LoadPointSchema> for PointName {
    fn from(point: LoadPointSchema) -> Self {
        match point {
            LoadPointSchema::Load => instrumentation::point_literal(b"sdk.load"),
        }
    }
}

/// Return the closed instrumentation point name for `Client::load`.
pub(super) fn load_point() -> PointName {
    PointName::from(LoadPointSchema::Load)
}

/// Wire shape wrapping one caller-supplied [`Request`] for boundary validation and conversion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RequestSchema {
    /// Caller-supplied Starlark rule-loading request.
    pub(super) request: Request,
}

/// Refusal emitted when [`RequestSchema`] fails boundary pre-check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum RequestSchemaError {
    /// Request contained no entry modules.
    #[error("request contains no entry modules")]
    EmptyEntries,
}

/// Active parent container frame paired structurally with its exact pending key or list buffer.
enum ParamFrameSchema {
    /// Partially translated list awaiting remaining elements from `rest`.
    List {
        /// Translated prefix elements.
        built: Vec<CoreParamValue>,
        /// Remaining public elements.
        rest: VecIntoIter<ParamValue>,
    },
    /// Partially translated map pairing `pending_key` 1-to-1 with the active child value.
    Map {
        /// Translated completed entries.
        built: BTreeMap<CoreParamKey, CoreParamValue>,
        /// Core key owned for the currently descending child value.
        pending_key: CoreParamKey,
        /// Remaining public entries.
        rest: BTreeMapIntoIter<ParamKey, ParamValue>,
    },
}

/// Single-loop state machine phase for exact, zero-fallback iterative [`ParamValue`] translation.
enum ParamPhaseSchema {
    /// Descend into the next owned public node.
    Descend(ParamValue),
    /// Ascend with a completed core value into the parent frame (or finish at root).
    Ascend(CoreParamValue),
}

/// Translate one recursive [`ParamValue`] into [`CoreParamValue`] iteratively without fallbacks.
fn read_param_value(root: ParamValue) -> CoreParamValue {
    let mut frames: Vec<ParamFrameSchema> = Vec::with_capacity(4_usize);
    let mut phase = ParamPhaseSchema::Descend(root);
    loop {
        match phase {
            ParamPhaseSchema::Descend(mut node) => match &mut node {
                ParamValue::Text(text) => {
                    let owned = mem::take(&mut text.0);
                    phase = ParamPhaseSchema::Ascend(CoreParamValue::Text(CoreParamText(
                        owned.into_boxed_str(),
                    )));
                }
                ParamValue::Number(num) => {
                    phase =
                        ParamPhaseSchema::Ascend(CoreParamValue::Number(CoreParamNumber(num.0)));
                }
                ParamValue::True => phase = ParamPhaseSchema::Ascend(CoreParamValue::True),
                ParamValue::False => phase = ParamPhaseSchema::Ascend(CoreParamValue::False),
                ParamValue::List(items) => {
                    let owned = mem::take(items);
                    let len = owned.len();
                    let mut iter = owned.into_iter();
                    if let Some(first) = iter.next() {
                        let mut built: Vec<CoreParamValue> = core::iter::empty().collect();
                        built.reserve(len);
                        frames.push(ParamFrameSchema::List { built, rest: iter });
                        phase = ParamPhaseSchema::Descend(first);
                    } else {
                        let empty: Vec<CoreParamValue> = core::iter::empty().collect();
                        phase = ParamPhaseSchema::Ascend(CoreParamValue::List(empty));
                    }
                }
                ParamValue::Map(entries) => {
                    let owned = mem::take(entries);
                    let mut iter = owned.into_iter();
                    if let Some((first_key, first_val)) = iter.next() {
                        let built: BTreeMap<CoreParamKey, CoreParamValue> =
                            core::iter::empty().collect();
                        frames.push(ParamFrameSchema::Map {
                            built,
                            pending_key: CoreParamKey(first_key.0.into_boxed_str()),
                            rest: iter,
                        });
                        phase = ParamPhaseSchema::Descend(first_val);
                    } else {
                        let empty: BTreeMap<CoreParamKey, CoreParamValue> =
                            core::iter::empty().collect();
                        phase = ParamPhaseSchema::Ascend(CoreParamValue::Map(empty));
                    }
                }
            },
            ParamPhaseSchema::Ascend(val) => match frames.pop() {
                None => return val,
                Some(ParamFrameSchema::List {
                    mut built,
                    mut rest,
                }) => {
                    built.push(val);
                    if let Some(next) = rest.next() {
                        frames.push(ParamFrameSchema::List { built, rest });
                        phase = ParamPhaseSchema::Descend(next);
                    } else {
                        phase = ParamPhaseSchema::Ascend(CoreParamValue::List(built));
                    }
                }
                Some(ParamFrameSchema::Map {
                    mut built,
                    pending_key,
                    mut rest,
                }) => {
                    drop(built.insert(pending_key, val));
                    if let Some((next_key, next_val)) = rest.next() {
                        frames.push(ParamFrameSchema::Map {
                            built,
                            pending_key: CoreParamKey(next_key.0.into_boxed_str()),
                            rest,
                        });
                        phase = ParamPhaseSchema::Descend(next_val);
                    } else {
                        phase = ParamPhaseSchema::Ascend(CoreParamValue::Map(built));
                    }
                }
            },
        }
    }
}

/// Translate one public [`Entry`] into [`CoreEntry`].
fn read_entry(entry: Entry) -> CoreEntry {
    CoreEntry {
        id: entry.id,
        path: CoreScriptPath(entry.path.0.into_boxed_str()),
        source: CoreSource(entry.source.0.into_boxed_str()),
        params: entry
            .params
            .into_iter()
            .map(|(key, value)| {
                (
                    CoreParamKey(key.0.into_boxed_str()),
                    read_param_value(value),
                )
            })
            .collect(),
    }
}

impl TryFrom<RequestSchema> for CoreRequest {
    type Error = RequestSchemaError;

    fn try_from(schema: RequestSchema) -> Result<Self, Self::Error> {
        if schema.request.entries.is_empty() {
            return Err(RequestSchemaError::EmptyEntries);
        }
        Ok(Self {
            entries: schema.request.entries.into_iter().map(read_entry).collect(),
            libraries: schema
                .request
                .libraries
                .into_iter()
                .map(|(path, source)| {
                    (
                        CoreScriptPath(path.0.into_boxed_str()),
                        CoreSource(source.0.into_boxed_str()),
                    )
                })
                .collect(),
        })
    }
}

/// Decode and validate one caller-supplied [`Request`] into [`CoreRequest`].
pub(super) fn read(request: Request) -> Result<CoreRequest, Error> {
    CoreRequest::try_from(RequestSchema { request }).map_err(map_schema_error)
}

/// Translate a [`RequestSchemaError`] into the public [`Error`] vocabulary.
const fn map_schema_error(error: RequestSchemaError) -> Error {
    match error {
        RequestSchemaError::EmptyEntries => Error::EmptyEntries,
    }
}

/// Translate a core [`BindingError`] into the public [`Error`] vocabulary.
pub(super) fn map_error(error: BindingError) -> Error {
    match error {
        BindingError::EmptyEntries => Error::EmptyEntries,
        BindingError::BlankRuleId => Error::BlankRuleId,
        BindingError::DuplicateRuleId => Error::DuplicateRuleId,
        BindingError::BlankPath => Error::BlankPath,
        BindingError::BlankParamKey => Error::BlankParamKey,
        BindingError::ParamBudgetExceeded => Error::ParamBudgetExceeded,
        BindingError::UnknownImport(detail) => Error::UnknownImport(ErrorDetail(detail.0)),
        BindingError::CyclicImport => Error::CyclicImport,
        BindingError::Evaluation(detail) => Error::Evaluation(ErrorDetail(detail.0)),
        BindingError::InvalidExport(detail) => Error::InvalidExport(ErrorDetail(detail.0)),
    }
}
