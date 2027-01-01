//! Formatting, ergonomic conversions, and stack-safe `Clone`/`Drop` implementations for binding types.

use super::types::{ErrorDetail, ParamKey, ParamNumber, ParamText, ParamValue, ScriptFile, Source};
use core::fmt::{Display, Formatter, Result as FmtResult};
use core::mem;
use core::slice::Iter as SliceIter;
use std::collections::BTreeMap;
use std::collections::btree_map::Iter as BTreeMapIter;

impl Display for ErrorDetail {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_ref())
    }
}

impl From<&str> for ScriptFile {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for ScriptFile {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for Source {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for Source {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for ParamKey {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for ParamKey {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for ParamText {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<String> for ParamText {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<i64> for ParamNumber {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<&str> for ParamValue {
    fn from(value: &str) -> Self {
        Self::Text(ParamText::from(value))
    }
}

impl From<String> for ParamValue {
    fn from(value: String) -> Self {
        Self::Text(ParamText::from(value))
    }
}

impl From<i64> for ParamValue {
    fn from(value: i64) -> Self {
        Self::Number(ParamNumber(value))
    }
}

/// Active parent container frame paired structurally with its exact pending key or list buffer.
enum CloneFrame<'a> {
    /// Partially cloned list awaiting remaining elements from `rest`.
    List {
        /// Cloned prefix elements.
        built: Vec<ParamValue>,
        /// Remaining borrowed elements.
        rest: SliceIter<'a, ParamValue>,
    },
    /// Partially cloned map pairing `pending_key` 1-to-1 with the active child value.
    Map {
        /// Cloned completed entries.
        built: BTreeMap<ParamKey, ParamValue>,
        /// Key owned for the currently descending child value.
        pending_key: ParamKey,
        /// Remaining borrowed entries.
        rest: BTreeMapIter<'a, ParamKey, ParamValue>,
    },
}

/// Single-loop state machine phase for exact, zero-fallback iterative [`ParamValue::clone`].
enum ClonePhase<'a> {
    /// Descend into the next borrowed node.
    Descend(&'a ParamValue),
    /// Ascend with a completed cloned value into the parent frame (or finish at root).
    Ascend(ParamValue),
}

impl Clone for ParamValue {
    fn clone(&self) -> Self {
        let mut frames: Vec<CloneFrame<'_>> = Vec::with_capacity(4_usize);
        let mut phase = ClonePhase::Descend(self);
        loop {
            match phase {
                ClonePhase::Descend(node) => match node {
                    Self::Text(text) => {
                        phase =
                            ClonePhase::Ascend(Self::Text(ParamText(Box::from(text.0.as_ref()))));
                    }
                    Self::Number(num) => phase = ClonePhase::Ascend(Self::Number(*num)),
                    Self::True => phase = ClonePhase::Ascend(Self::True),
                    Self::False => phase = ClonePhase::Ascend(Self::False),
                    Self::List(items) => {
                        let mut iter = items.iter();
                        if let Some(first) = iter.next() {
                            let mut built: Vec<Self> = core::iter::empty().collect();
                            built.reserve(items.len());
                            frames.push(CloneFrame::List { built, rest: iter });
                            phase = ClonePhase::Descend(first);
                        } else {
                            let empty: Vec<Self> = core::iter::empty().collect();
                            phase = ClonePhase::Ascend(Self::List(empty));
                        }
                    }
                    Self::Map(entries) => {
                        let mut iter = entries.iter();
                        if let Some((first_key, first_val)) = iter.next() {
                            let built: BTreeMap<ParamKey, Self> = core::iter::empty().collect();
                            frames.push(CloneFrame::Map {
                                built,
                                pending_key: ParamKey(Box::from(first_key.0.as_ref())),
                                rest: iter,
                            });
                            phase = ClonePhase::Descend(first_val);
                        } else {
                            let empty: BTreeMap<ParamKey, Self> = core::iter::empty().collect();
                            phase = ClonePhase::Ascend(Self::Map(empty));
                        }
                    }
                },
                ClonePhase::Ascend(val) => match frames.pop() {
                    None => return val,
                    Some(CloneFrame::List {
                        mut built,
                        mut rest,
                    }) => {
                        built.push(val);
                        if let Some(next) = rest.next() {
                            frames.push(CloneFrame::List { built, rest });
                            phase = ClonePhase::Descend(next);
                        } else {
                            phase = ClonePhase::Ascend(Self::List(built));
                        }
                    }
                    Some(CloneFrame::Map {
                        mut built,
                        pending_key,
                        mut rest,
                    }) => {
                        drop(built.insert(pending_key, val));
                        if let Some((next_key, next_val)) = rest.next() {
                            frames.push(CloneFrame::Map {
                                built,
                                pending_key: ParamKey(Box::from(next_key.0.as_ref())),
                                rest,
                            });
                            phase = ClonePhase::Descend(next_val);
                        } else {
                            phase = ClonePhase::Ascend(Self::Map(built));
                        }
                    }
                },
            }
        }
    }
}

impl Drop for ParamValue {
    fn drop(&mut self) {
        let mut stack: Vec<Self> = Vec::new();
        match self {
            Self::List(items) => stack.append(items),
            Self::Map(entries) => stack.extend(mem::take(entries).into_values()),
            Self::Text(_) | Self::Number(_) | Self::True | Self::False => return,
        }
        while let Some(mut node) = stack.pop() {
            match &mut node {
                Self::List(items) => stack.append(items),
                Self::Map(entries) => stack.extend(mem::take(entries).into_values()),
                Self::Text(_) | Self::Number(_) | Self::True | Self::False => {}
            }
        }
    }
}
