//! Per-file group partitioning and grammar field-word projection service.
use super::interface::WordProjectionServicePort;
use super::types::GroupedRuleEntries;
use crate::file_visit::types::{FileDemand, PreparedGroups};
use crate::file_visit::types::{GroupKey, PreparedGroup};
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::screening_pass::types::FieldVocabulary;
use crate::scan::concepts::upfront_fill::types::GroupRuleEntry;
use crate::scan::types::{ScanBinding, ScanFile, ScanPoint};
use instrumentation::Instruments;
use ryo_language::NameText;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Groups active non-refused enabled bindings of `file` by `(load, language)`.
#[must_use = "Iterate the grouped bindings to screen each target group."]
fn group_entries_for_file(
    bindings: &[ScanBinding],
    groups: &BTreeMap<GroupKey, PreparedGroup>,
    file: &ScanFile<'_>,
    demand: &FileDemand,
) -> BTreeMap<GroupKey, Vec<GroupRuleEntry>> {
    let mut by_group: BTreeMap<GroupKey, Vec<GroupRuleEntry>> = BTreeMap::new();
    // Demand records refusals in enabled-rule order, including failures before group lookup.
    let mut refused = demand.initial_refusals.iter().peekable();
    for (rule_idx, enabled) in file.rules.rules.iter().enumerate() {
        let rule_index = Count::from(rule_idx);
        if refused
            .next_if(|item| item.rule_index == rule_index)
            .is_some()
        {
            continue;
        }
        let Some(spec) = bindings.get(usize::from(enabled.binding.0)) else {
            continue;
        };
        let key = GroupKey {
            load: spec.load,
            language: file.language,
        };
        let Some(group) = groups.get(&key) else {
            continue;
        };
        if !group.refusals.contains_key(&enabled.binding)
            && let Some(&binding) = group.place_to_binding.get(&enabled.binding)
        {
            by_group.entry(key).or_default().push(GroupRuleEntry {
                rule_index,
                binding,
                layout: spec.layout,
            });
        }
    }
    by_group
}

/// Bind projection policy once per worker.
pub(super) struct WordProjectionService<D, I> {
    /// Interning service for dynamic grammar field names.
    dictionaries: D,
    /// Recorder shared by this worker.
    instruments: I,
}

impl<D: InternServicePort, I: Instruments> WordProjectionService<D, I> {
    /// Bind the caller's dictionary service and recorder at construction.
    pub(super) const fn new(dictionaries: D, instruments: I) -> Self {
        Self {
            dictionaries,
            instruments,
        }
    }
}

impl<D: InternServicePort, I: Instruments> WordProjectionServicePort
    for WordProjectionService<D, I>
{
    fn group(
        &self,
        bindings: &[ScanBinding],
        groups: &PreparedGroups,
        file: &ScanFile<'_>,
        demand: &FileDemand,
    ) -> GroupedRuleEntries {
        self.instruments
            .measure(ScanPoint::ScanGroupEntries.into(), || {
                GroupedRuleEntries(group_entries_for_file(bindings, &groups.0, file, demand))
            })
    }

    fn refresh_file_fields(
        &self,
        fields: &[NameText<'_>],
        vocab: FieldVocabulary,
        dict: &mut Dictionary,
        buf: &mut WordSlice,
    ) {
        if vocab == FieldVocabulary::Fixed {
            return;
        }
        if fields.is_empty() {
            *buf = WordSlice::default();
            return;
        }
        let ids: Vec<_> = fields
            .iter()
            .map(|name| {
                self.dictionaries
                    .intern(dict, TextBytes::from(<&str>::from(*name).as_bytes()))
            })
            .collect();
        *buf = WordSlice::from_iter(ids);
    }
}
