//! Measured deterministic request validation service enforcing binding request bounds.

use super::interface::ValidationServicePort;
use instrumentation::{Instruments, PointName};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{ParamKey, ParamValue, Request};
use ryo_bindings::validation::schema::{MAX_PARAM_DEPTH, MAX_PARAM_NODES, ParamLimits};
use std::collections::{BTreeMap, BTreeSet};

/// Borrowed name key used for duplicate validation sets without per-item allocation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct BorrowedKey<'a>(&'a str);

/// Current nesting depth tracked on the iterative parameter validation stack.
#[derive(Clone, Copy)]
struct ParamDepth(usize);

/// Total visited parameter value nodes for one rule entry.
#[derive(Clone, Copy)]
struct ParamNodeCount(usize);

/// Pending frame on the iterative parameter validation worklist.
struct ParamFrame<'a> {
    /// Borrowed value being inspected.
    value: &'a ParamValue,
    /// Zero-based nesting depth from the parameter root.
    depth: ParamDepth,
}

/// Validate one entry's parameters iteratively with bounded depth, node count, and non-blank keys.
fn validate_entry_params(params: &BTreeMap<ParamKey, ParamValue>) -> Result<(), BindingError> {
    let limits = ParamLimits {
        max_depth: MAX_PARAM_DEPTH,
        max_nodes: MAX_PARAM_NODES,
    };
    if params.is_empty() {
        return Ok(());
    }
    let mut visited = ParamNodeCount(0_usize);
    let mut stack: Vec<ParamFrame<'_>> = Vec::new();
    params.iter().try_for_each(|(param_key, value)| {
        let key = param_key.0.as_ref();
        if key.is_empty() || key.trim() != key {
            return Err(BindingError::BlankParamKey);
        }
        visited.0 = visited.0.saturating_add(1_usize);
        if visited.0 > limits.max_nodes {
            return Err(BindingError::ParamBudgetExceeded);
        }
        match value {
            ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::True | ParamValue::False => {
                Ok(())
            }
            ParamValue::List(_) | ParamValue::Map(_) => {
                if stack.is_empty() {
                    stack.reserve(params.len().min(64_usize));
                }
                stack.push(ParamFrame {
                    value,
                    depth: ParamDepth(0_usize),
                });
                Ok(())
            }
        }
    })?;
    while let Some(frame) = stack.pop() {
        if frame.depth.0 > limits.max_depth {
            return Err(BindingError::ParamBudgetExceeded);
        }
        if frame.depth.0 > 0_usize {
            visited.0 = visited.0.saturating_add(1_usize);
            if visited.0 > limits.max_nodes {
                return Err(BindingError::ParamBudgetExceeded);
            }
        }
        match frame.value {
            ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::True | ParamValue::False => {}
            ParamValue::List(items) => {
                if items.len() > limits.max_nodes.saturating_sub(visited.0) {
                    return Err(BindingError::ParamBudgetExceeded);
                }
                let next_depth = ParamDepth(frame.depth.0.saturating_add(1_usize));
                stack.extend(items.iter().rev().map(|item| ParamFrame {
                    value: item,
                    depth: next_depth,
                }));
            }
            ParamValue::Map(entries) => {
                if entries.len() > limits.max_nodes.saturating_sub(visited.0) {
                    return Err(BindingError::ParamBudgetExceeded);
                }
                let next_depth = ParamDepth(frame.depth.0.saturating_add(1_usize));
                entries.iter().rev().try_for_each(|(entry_key, val)| {
                    let raw = entry_key.0.as_ref();
                    if raw.is_empty() || raw.trim() != raw {
                        return Err(BindingError::BlankParamKey);
                    }
                    stack.push(ParamFrame {
                        value: val,
                        depth: next_depth,
                    });
                    Ok(())
                })?;
            }
        }
    }
    Ok(())
}

/// Validate a single [`Request`] without heap allocation on single-entry scalar requests.
fn validate_request(request: &Request) -> Result<(), BindingError> {
    if request.entries.is_empty() {
        return Err(BindingError::EmptyEntries);
    }
    request.libraries.keys().try_for_each(|lib_path| {
        let path = lib_path.0.as_ref();
        if path.is_empty() || path.trim() != path {
            return Err(BindingError::BlankPath);
        }
        Ok(())
    })?;
    if let [entry] = request.entries.as_slice() {
        let rule_id = entry.id.0.as_ref();
        if rule_id.is_empty() || rule_id.trim() != rule_id {
            return Err(BindingError::BlankRuleId);
        }
        let entry_path = entry.path.0.as_ref();
        if entry_path.is_empty() || entry_path.trim() != entry_path {
            return Err(BindingError::BlankPath);
        }
        return validate_entry_params(&entry.params);
    }
    let mut seen_rules: BTreeSet<BorrowedKey<'_>> = BTreeSet::new();
    request.entries.iter().try_for_each(|entry| {
        let rule_id = entry.id.0.as_ref();
        if rule_id.is_empty() || rule_id.trim() != rule_id {
            return Err(BindingError::BlankRuleId);
        }
        if !seen_rules.insert(BorrowedKey(rule_id)) {
            return Err(BindingError::DuplicateRuleId);
        }
        let entry_path = entry.path.0.as_ref();
        if entry_path.is_empty() || entry_path.trim() != entry_path {
            return Err(BindingError::BlankPath);
        }
        validate_entry_params(&entry.params)
    })
}

/// Measured service validating binding [`Request`] payloads.
#[derive(Clone, Debug)]
pub(super) struct ValidationService<I: Instruments> {
    /// Measurement kit bound at service construction.
    instruments: I,
}

impl<I: Instruments> ValidationService<I> {
    /// Bind the measurement kit once at construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ValidationServicePort for ValidationService<I> {
    fn validate(&self, request: &Request) -> Result<(), BindingError> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ValidationService.validate)
            )),
            || validate_request(request),
        )
    }
}
