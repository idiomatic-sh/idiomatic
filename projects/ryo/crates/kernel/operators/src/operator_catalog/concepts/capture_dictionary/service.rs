//! Resolve a file or dictionary entry and intern its selected captures.
use super::interface::{CaptureDictionaryServicePort, CaptureDictionarySessionServicePort};
use super::types::{CaptureLookup, CaptureSpelling, CapturedGroups, SlotOrdinal};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::concepts::capture_walk::interface::{
    CaptureWalkServicePort as CaptureTraversal, CaptureWalkSessionServicePort as _,
};
use crate::operator_catalog::concepts::capture_walk::types::{
    PathFragment, PatternFragment, SlotRange,
};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::table::types::{CellKind, CellWord};

/// The retained worker selection or one active loan issued by it.
#[derive(Clone)]
pub(super) struct CaptureDictionaryService<State>(State);
/// Worker selection retained across file and row loans.
#[derive(Clone)]
pub(super) struct DictionarySelection<I, T> {
    /// Observer selected by the caller.
    instruments: I,
    /// Selected slot traversal.
    traversal: T,
}
impl<I: Instruments, T: CaptureTraversal> CaptureDictionaryService<DictionarySelection<I, T>> {
    /// Install the worker's selections.
    pub(super) const fn new(instruments: I, traversal: T) -> Self {
        Self(DictionarySelection {
            instruments,
            traversal,
        })
    }
}
impl<I: Instruments, T: CaptureTraversal> CaptureDictionaryServicePort
    for CaptureDictionaryService<DictionarySelection<I, T>>
{
    type Kit = I;
    fn observer(&self) -> &I {
        &self.0.instruments
    }
    type Traversal = T;
    fn traversal(&self) -> &T {
        &self.0.traversal
    }
    type Session<'a, File: FileResourcesServicePort + 'a>
        = CaptureDictionaryService<DictionaryScan<'a, Self, File>>
    where
        Self: 'a;
}

/// Exclusive file state and traversal selected for this dictionary.
#[derive(Debug)]
pub(super) struct DictionaryScan<'a, Policy, File> {
    /// Dictionary strategy retained by the worker.
    policy: &'a Policy,
    /// The active file and dictionary.
    resources: &'a mut File,
    /// Pattern prepared for this column.
    pattern: PatternFragment<'a>,
    /// Optional path separator characters.
    separators: PathFragment<'a>,
    /// Selected positions in the pattern.
    captures: &'a [Option<SlotOrdinal>],
    /// Backtracking stack reused across paths.
    slots: Vec<SlotRange>,
    /// Mutable copy for interning while borrowing the same dictionary.
    spelling: CaptureSpelling,
}

impl<'a, Policy, File>
    From<(
        &'a Policy,
        &'a mut File,
        PatternFragment<'a>,
        PathFragment<'a>,
        &'a [Option<SlotOrdinal>],
    )> for CaptureDictionaryService<DictionaryScan<'a, Policy, File>>
{
    fn from(
        (policy, resources, pattern, separators, captures): (
            &'a Policy,
            &'a mut File,
            PatternFragment<'a>,
            PathFragment<'a>,
            &'a [Option<SlotOrdinal>],
        ),
    ) -> Self {
        Self(DictionaryScan {
            policy,
            resources,
            pattern,
            separators,
            captures,
            slots: Vec::new(),
            spelling: CaptureSpelling::default(),
        })
    }
}

impl<P: CaptureDictionaryServicePort, File: FileResourcesServicePort>
    CaptureDictionarySessionServicePort for CaptureDictionaryService<DictionaryScan<'_, P, File>>
{
    type Traversal = P::Traversal;
    fn match_groups(
        &mut self,
        key: CellWord,
        kind: CellKind,
    ) -> Result<CaptureLookup, OperatorFault> {
        let scan = &mut self.0;
        scan.policy.observer().measure_leaf(
            concat!(module_path!(), stringify!(::), stringify!(match_groups)).into(),
            || {
                scan.spelling.0.clear();
                if kind == CellKind::File {
                    let frozen = scan.resources.capture_path(key)?;
                    scan.spelling
                        .0
                        .extend_from_slice(TextBytes::from(&frozen).into());
                } else {
                    let identifier = u32::try_from(u64::from(key))
                        .map_err(|_cause| OperatorFault::UnboundCaptureText)?;
                    if identifier == u32::from(scan.resources.absent_word()) {
                        return Ok(CaptureLookup::Unavailable);
                    }
                    let symbols = scan.resources.symbols();
                    if u64::from(identifier) >= u64::from(TextCount::from(&*symbols)) {
                        return Err(OperatorFault::UnboundCaptureText);
                    }
                    scan.spelling
                        .0
                        .extend_from_slice(TextBytes::from(&symbols[identifier.into()]).into());
                }
                let Ok(text) = std::str::from_utf8(&scan.spelling.0) else {
                    return Ok(CaptureLookup::Unavailable);
                };
                let text = PathFragment(text);
                let mut ids = Vec::new();
                let mut count = 0;
                {
                    let traversal = scan.policy.traversal();
                    let mut walk = <Self::Traversal as CaptureTraversal>::Walk::from((
                        traversal,
                        text,
                        scan.separators,
                        &mut scan.slots,
                        |spans: &[SlotRange]| {
                            count += 1;
                            for capture in scan.captures {
                                // A requested name absent from this match contributes an empty symbol.
                                let bytes = capture
                                    .and_then(|slot| spans.get(slot.0))
                                    .and_then(|range| text.0.as_bytes().get(range.0.clone()))
                                    .unwrap_or(&[]);
                                ids.push(scan.resources.intern_word(bytes.into()));
                            }
                        },
                    ));
                    walk.walk(scan.pattern, 0.into());
                }
                Ok(CaptureLookup::Examined(CapturedGroups {
                    matches: count.into(),
                    ids,
                }))
            },
        )
    }
}
