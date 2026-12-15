//! Per-file lend completeness, field refresh, group partitioning, and position-word projection helpers.

use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::file_visit::types::{FrozenScan, GroupKey, PreparedGroup};
use crate::scan::concepts::screening_pass::types::{
    FieldVocabulary, FileLend, LendState, WordProjectionMode,
};
use crate::scan::concepts::upfront_fill::types::GroupRuleEntry;
use crate::scan::types::ScanFile;
use crate::screen::concepts::screen_plan::interface::ScreenPlan as _;
use crate::screen::concepts::word_demand::interface::WordDemand as _;
use crate::screen::types::{
    Completeness, NonAsciiBareWord, ParseRecovery, ProjectionCoverage, Verdict,
};
use ryo_language::{NameText, SyntaxCompleteness};
use ryo_programs::TreeNeed;
use ryo_symbols::{
    intern::types::Dictionary,
    lookup::types::{TextBytes, TextId},
};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;

/// Computes [`LendState`] from a borrowed [`FileLend`].
#[must_use = "Use LendState to control contents screening, up-front filling, and checks."]
pub(crate) fn lend_completeness<F, I>(lend: &FileLend<'_, '_, F, I>) -> LendState
where
    F: FactAccess<I>,
{
    match lend {
        FileLend::Lent(file) => {
            let syntax_ok = file.completeness.syntax == SyntaxCompleteness::Complete;
            let lexical_ok = file.completeness.lexical == SyntaxCompleteness::Complete;
            let parse = if syntax_ok {
                ParseRecovery::Whole
            } else {
                ParseRecovery::Recovered
            };
            let cov = |ok| {
                if ok {
                    ProjectionCoverage::Complete
                } else {
                    ProjectionCoverage::Partial
                }
            };
            LendState {
                parse,
                completeness: Completeness {
                    kinds: cov(syntax_ok),
                    fields: cov(syntax_ok),
                    words: cov(lexical_ok),
                },
            }
        }
        FileLend::NotLent => LendState {
            parse: ParseRecovery::Whole,
            completeness: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
        },
    }
}

/// Groups active non-refused enabled bindings of `file` by `(load, language)`.
#[must_use = "Iterate the grouped bindings to screen each target group."]
pub(crate) fn group_entries_for_file<H, P, O, I>(
    shared: &FrozenScan<'_, H, I>,
    file: &ScanFile<'_, P, O>,
) -> BTreeMap<GroupKey, Vec<GroupRuleEntry>>
where
    I: instrumentation::Instruments,
{
    let mut by_group: BTreeMap<GroupKey, Vec<GroupRuleEntry>> = BTreeMap::new();
    for (rule_idx, enabled) in file.rules.rules.iter().enumerate() {
        let Some(spec) = shared.state().bindings.get(usize::from(enabled.binding.0)) else {
            continue;
        };
        let key = GroupKey {
            load: spec.load,
            language: file.language,
        };
        let Some(group) = shared.state().groups.get(&key) else {
            continue;
        };
        if !group.refusals.contains_key(&enabled.binding)
            && let Some(&binding) = group.place_to_binding.get(&enabled.binding)
        {
            by_group.entry(key).or_default().push(GroupRuleEntry {
                rule_index: Count::from(rule_idx),
                binding,
                layout: spec.layout,
            });
        }
    }
    by_group
}

/// Reports whether any active binding in `group` has pre-fill content word clauses.
#[must_use = "Inspect presence to decide whether contents pass needs projected position words."]
pub(crate) fn contents_needs_position_words(
    group: &PreparedGroup,
    entries: &[GroupRuleEntry],
) -> Presence {
    if entries
        .iter()
        .any(|entry| group.screens.has_word_clauses(entry.binding) == Presence::Present)
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether `group`'s reserved absent word is `TextId(0)`, guaranteeing `dict.find`
/// never collides with the sentinel `TextId(0)`.
#[must_use = "Inspect presence to decide whether FindOnly projection is collision-free."]
pub(crate) fn can_find_only(group: &PreparedGroup) -> Presence {
    if group.absent == AbsentWord::Known(TextId::from(0_u32)) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether surviving bindings require projected position words for checks and whether
/// any surviving binding requires interning unseen tokens (`TextMatching`/`SyntaxMatches`).
#[must_use = "Use returned WordProjectionMode to decide whether checks need word projection."]
pub(crate) fn surviving_word_demand(
    group: &PreparedGroup,
    entries: &[GroupRuleEntry],
    verdicts: &[Verdict],
) -> Option<WordProjectionMode> {
    let mut needs_words = false;
    let mut needs_intern = can_find_only(group) == Presence::Absent;
    for (entry, &verdict) in entries.iter().zip(verdicts.iter()) {
        if verdict == Verdict::Skip {
            continue;
        }
        let gate_needs_words = ryo_programs::gate_reads(&group.bound, entry.binding)
            .is_ok_and(|gate| gate.gate_tree.contains(&TreeNeed::Words));
        if gate_needs_words
            || group
                .screens
                .tree_needs(entry.binding)
                .contains(&TreeNeed::Words)
        {
            needs_words = true;
        }
        if group.screens.needs_word_interning(entry.binding) == Presence::Present {
            needs_words = true;
            needs_intern = true;
        }
    }
    if !needs_words {
        None
    } else if needs_intern {
        Some(WordProjectionMode::Intern)
    } else {
        Some(WordProjectionMode::FindOnly)
    }
}

/// Reports whether `spelling` is a bare identifier-like token whose parser-normalized spelling
/// can differ from its raw source text: either a non-ASCII identifier (e.g. NFKC-normalized
/// `\uff45\uff56\uff41\uff4c` -> `eval`) or a backslash-escaped identifier (e.g. `\u0066oo` -> `foo`).
///
/// Comments (`# ...`, `// ...`, `/* ... */`) and quoted strings (`"..."`, `'...'`, `` `...` ``)
/// return `NonAsciiBareWord::Absent` so normal UTF-8 comments and strings never disable `FactColumn` clauses.
#[must_use = "Inspect NonAsciiBareWord to decide whether FactColumn clauses must be bypassed."]
pub(crate) fn is_normalizable_bare_word(spelling: NameText<'_>) -> NonAsciiBareWord {
    let text = <&str>::from(spelling);
    let bytes = text.as_bytes();
    let Some(&first) = bytes.first() else {
        return NonAsciiBareWord::Absent;
    };
    if !text.is_ascii()
        && bytes.iter().all(|&byte| {
            !byte.is_ascii() || byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
        })
    {
        return NonAsciiBareWord::Present;
    }
    if bytes.contains(&b'\\')
        && (!first.is_ascii() || matches!(first, b'\\' | b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$'))
        && bytes
            .iter()
            .all(|&byte| !byte.is_ascii_whitespace() && !matches!(byte, b'\'' | b'"' | b'`'))
    {
        NonAsciiBareWord::Present
    } else {
        NonAsciiBareWord::Absent
    }
}

/// Group admitted file entries by load and language before screening.
#[derive(Debug)]
pub(crate) struct FileEntryGrouper<I> {
    /// Measuring adapter supplied at construction.
    instruments: I,
}

impl<I> FileEntryGrouper<I>
where
    I: instrumentation::Instruments,
{
    /// Bind the recorder when the scan service is built.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Group admitted file entries by load and language before screening.
    pub(crate) fn group<H, P, O>(
        &self,
        shared: &FrozenScan<'_, H, I>,
        file: &ScanFile<'_, P, O>,
    ) -> BTreeMap<GroupKey, Vec<GroupRuleEntry>> {
        self.instruments.measure(
            crate::scan::types::ScanPoint::ScanGroupEntries.into(),
            || group_entries_for_file(shared, file),
        )
    }
}

/// Bind spelling translation for this worker's file relations.
#[derive(Debug)]
pub(crate) struct FieldWords<D> {
    /// Worker vocabulary.
    dictionaries: D,
}
impl<D: ryo_symbols::intern::interface::InternServicePort> FieldWords<D> {
    /// Install the selected dictionary operations once.
    pub(crate) fn new(dictionaries: D) -> Self {
        Self { dictionaries }
    }
    /// Interns per-file grammar field words when the language does not have a fixed field vocabulary.
    pub(crate) fn refresh_file_fields<F, I>(
        &self,
        lend: &FileLend<'_, '_, F, I>,
        vocab: FieldVocabulary,
        dict: &mut Dictionary,
        buf: &mut WordSlice,
    ) where
        I: instrumentation::Instruments,
        F: FactAccess<I>,
    {
        if vocab == FieldVocabulary::Fixed {
            return;
        }
        if let FileLend::Lent(num_file) = lend {
            let ids: Vec<_> = num_file
                .fields
                .0
                .iter()
                .map(|name| {
                    self.dictionaries
                        .intern(dict, TextBytes::from(<&str>::from(*name).as_bytes()))
                })
                .collect();
            *buf = WordSlice::from_ids(ids);
        } else {
            *buf = WordSlice::default();
        }
    }
}
