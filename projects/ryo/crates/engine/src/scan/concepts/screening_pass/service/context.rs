//! Screening completeness, bare-word normalization, and group context helpers.
use super::super::types::{
    FieldVocabulary, GroupScreenRequest, GroupViewInputs, LendState, ScreenedFile, ScreenedRule,
    WordProjectionMode, WordProjectionState,
};
use crate::answers::types::AbsentWord;
use crate::file_visit::types::{FrozenScan, PreparedGroup};
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, ExtentBounds};
use crate::scan::concepts::upfront_fill::types::{GroupRuleEntry, UpfrontFillContext};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, FileRead, HostSource, ScanFile};
use crate::screen::types::{
    Completeness, NonAsciiBareWord, ParseRecovery, PositionWords, ProjectionCoverage, ScreenDemand,
    ScreenResults, Verdict,
};
use ryo_language::NameText;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::types::FileCompleteness;
use ryo_operators::run::types::TextCarriage;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::{BoundCutView, BoundGateReadsView, BoundPrograms, TreeNeed};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::{CellWord, Count};
use ryo_tree::tree_read::types::{FileColumns, FileSummary, Presence, SpanValidity};
use std::collections::BTreeMap;

/// Returns [`Presence::Present`] when post-upfront word projection must upgrade or initialize words.
pub(super) fn needs_post_word_projection(
    state: WordProjectionState,
    needed: WordProjectionMode,
) -> Presence {
    if matches!(
        (state, needed),
        (WordProjectionState::NotProjected, _)
            | (WordProjectionState::FindOnly, WordProjectionMode::Intern)
    ) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Returns zeroed screening counters for a group checks pass.
pub(super) fn empty_screen_results() -> ScreenResults {
    ScreenResults {
        distinct_pairs: Count::from(0_usize),
        literal_positions: Count::from(0_usize),
    }
}

/// Collects binding ordinals for one group's enabled rule entries.
pub(super) fn binding_numbers_of(entries: &[GroupRuleEntry]) -> Vec<BindingNumber> {
    entries.iter().map(|entry| entry.binding).collect()
}

/// Accumulates group screening counts into the worker's running totals.
pub(super) fn add_screen_counts(
    last_distinct_pairs: &mut Count,
    last_literal_positions: &mut Count,
    counts: ScreenResults,
) {
    *last_distinct_pairs = Count::from(
        usize::from(*last_distinct_pairs).saturating_add(usize::from(counts.distinct_pairs)),
    );
    *last_literal_positions = Count::from(
        usize::from(*last_literal_positions).saturating_add(usize::from(counts.literal_positions)),
    );
}

/// Copies per-group screening verdicts into their corresponding per-rule result slots.
pub(super) fn apply_group_verdicts(
    entries: &[GroupRuleEntry],
    verdicts: &[Verdict],
    results: &mut [ScreenedRule],
) {
    for (entry, &verdict) in entries.iter().zip(verdicts.iter()) {
        if let Some(slot) = results.get_mut(usize::from(entry.rule_index)) {
            slot.verdict = verdict;
        }
    }
}

/// Computes [`LendState`] from an optional file completeness summary (`None` when no file was lent).
#[must_use = "Use LendState to control contents screening, up-front filling, and checks."]
pub(super) fn lend_completeness(completeness: Option<FileCompleteness>) -> LendState {
    match completeness {
        Some(file_comp) => {
            let syntax_ok = file_comp.syntax == SyntaxCompleteness::Complete;
            let lexical_ok = file_comp.lexical == SyntaxCompleteness::Complete;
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
        None => LendState {
            parse: ParseRecovery::Whole,
            completeness: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
        },
    }
}

/// Reports whether any active binding in `group` has pre-fill content word clauses.
#[must_use = "Inspect presence to decide whether contents pass needs projected position words."]
pub(super) fn contents_needs_position_words(
    group: &PreparedGroup,
    entries: &[GroupRuleEntry],
) -> Presence {
    if entries.iter().any(|entry| {
        ScreenDemand::from((&group.screens, entry.binding)).has_word_clauses == Presence::Present
    }) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether `group`'s reserved absent word is `TextId(0)`, guaranteeing `dict.find`
/// never collides with the sentinel `TextId(0)`.
#[must_use = "Inspect presence to decide whether FindOnly projection is collision-free."]
fn can_find_only(group: &PreparedGroup) -> Presence {
    if group.absent == AbsentWord::Known(TextId::from(0_u32)) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether `group` prefers `FindOnly` or `Intern` when projecting contents position words.
pub(super) fn contents_word_mode(group: &PreparedGroup) -> WordProjectionMode {
    if can_find_only(group) == Presence::Present {
        WordProjectionMode::FindOnly
    } else {
        WordProjectionMode::Intern
    }
}

/// Reports whether surviving bindings require projected position words for checks and whether
/// any surviving binding requires interning unseen tokens (`TextMatching`/`SyntaxMatches`).
#[must_use = "Use returned WordProjectionMode to decide whether checks need word projection."]
pub(super) fn surviving_word_demand(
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
        let gate_needs_words = BoundGateReadsView::from((&group.bound, entry.binding))
            .0
            .is_ok_and(|gate| gate.gate_tree.contains(&TreeNeed::Words));
        if gate_needs_words
            || ScreenDemand::from((&group.screens, entry.binding))
                .tree_needs
                .contains(&TreeNeed::Words)
        {
            needs_words = true;
        }
        if ScreenDemand::from((&group.screens, entry.binding)).needs_word_interning
            == Presence::Present
        {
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
/// can differ from its raw source text: either a non-ASCII identifier or a backslash-escaped identifier.
#[must_use = "Inspect NonAsciiBareWord to decide whether FactColumn clauses must be bypassed."]
pub(super) fn is_normalizable_bare_word(spelling: NameText<'_>) -> NonAsciiBareWord {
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

/// Builds initial `Verdict::Run` result slots for every enabled binding in `file`.
pub(super) fn init_rule_verdicts(file: &ScanFile<'_>) -> Vec<ScreenedRule> {
    file.rules
        .rules
        .iter()
        .map(|rule| ScreenedRule {
            binding: rule.binding,
            verdict: Verdict::Run,
        })
        .collect()
}

/// Returns default `Verdict::Run` entries when group screening does not apply.
pub(super) fn default_screened_file(file: &ScanFile<'_>) -> ScreenedFile {
    ScreenedFile::from(init_rule_verdicts(file))
}

/// Builds an [`UpfrontFillContext`] for either pre-checks upfront fills or post-checks tail fills.
pub(super) fn fill_context<'a>(
    catalog: &'a CatalogSnapshot,
    group: &'a PreparedGroup,
    request: &'a GroupScreenRequest<'a>,
) -> UpfrontFillContext<'a> {
    UpfrontFillContext {
        catalog,
        group,
        entries: request.entries,
        binding_nums: request.binding_nums,
        verdicts: request.verdicts,
        language_name: request.ctx.language_name,
        source_bytes: Count::from(<&[u8]>::from(request.ctx.source_bytes).len()),
        file: request.ctx.file,
    }
}

/// Resolves the language name for `language` from the frozen scan vocabularies.
pub(super) fn resolve_group_language_name(
    shared: &FrozenScan<'_>,
    language: FileLanguage,
) -> LanguageName {
    match language {
        FileLanguage::Claimed(lang_num) => {
            let idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
            match shared.vocabularies.get(idx) {
                Some(vocab) => vocab.name.clone(),
                None => LanguageName::from(String::new()),
            }
        }
        FileLanguage::Unclaimed => LanguageName::from(String::new()),
    }
}

/// Computes extent bounds from a lent tree and source bytes for checks filling.
pub(super) fn check_extent_bounds(
    home: FileId,
    tree: &FileColumns,
    source: FileBytes<'_>,
) -> ExtentBounds {
    ExtentBounds {
        home,
        elements: Count::from(usize::from(FileSummary::from(tree).elements)),
        bytes: Count::from(<&[u8]>::from(source).len()),
    }
}

/// Builds static per-group projection inputs shared between contents and checks passes.
pub(super) fn build_group_view_inputs<'a, T>(
    request: &GroupScreenRequest<'a>,
    group: &'a PreparedGroup,
    catalog: &'a CatalogSnapshot,
    hosted: &'a BTreeMap<HostSource, Result<T, FileRefusal>>,
    field_words: &'a [CellWord],
    position_words: &'a [TextId],
) -> GroupViewInputs<'a, T> {
    GroupViewInputs {
        language_name: request.ctx.language_name,
        file_id: request.ctx.file.file,
        path: request.ctx.file.path,
        source: request.ctx.source_bytes,
        lend_state: request.ctx.lend_state,
        position_words: if position_words.is_empty() {
            PositionWords::NotProjected
        } else {
            PositionWords::Projected(position_words)
        },
        group,
        catalog,
        field_words: match request.projection.vocab {
            FieldVocabulary::Fixed => group.fixed_field_words.as_ref(),
            FieldVocabulary::PerFile => field_words,
        },
        vocab: request.projection.vocab,
        hosted,
        file_language: request.key.language,
    }
}

/// Forces split-cut bindings back to `Verdict::Run` after contents screening.
pub(super) fn force_split_verdicts(
    bound: &BoundPrograms,
    binding_nums: &[BindingNumber],
    verdicts: &mut [Verdict],
) {
    for (verdict, &binding_num) in verdicts.iter_mut().zip(binding_nums.iter()) {
        if matches!(
            BoundCutView::from((bound, binding_num)).0,
            Ok(RuleCut::Split(_))
        ) {
            *verdict = Verdict::Run;
        }
    }
}

/// Extracts source bytes when a file read succeeded or an empty slice otherwise.
pub(super) fn available_source_bytes(read: FileRead<'_>) -> FileBytes<'_> {
    match read {
        FileRead::Available { bytes, .. } => bytes,
        FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
    }
}

/// A screen cannot certify a skip or exact result when base text may fault.
/// Let the operator decide whether the binding actually reads that spelling.
pub(super) fn preserve_text_faults(
    group: &PreparedGroup,
    tree: &FileColumns,
    request: &mut GroupScreenRequest<'_>,
) {
    let length = Count::from(<&[u8]>::from(request.ctx.source_bytes).len());
    if SpanValidity::from((tree, length, Presence::Absent)).invalid_text == Presence::Present
        && group
            .text_kinds
            .iter()
            .enumerate()
            .any(|(index, carriage)| {
                *carriage == TextCarriage::Carries
                    && u16::try_from(index).is_ok_and(|code| {
                        SpanValidity::from((tree, code.into(), length, Presence::Absent))
                            .invalid_text
                            == Presence::Present
                    })
            })
    {
        for (binding, verdict) in request.binding_nums.iter().zip(&mut *request.verdicts) {
            if group.walk.token_bindings.contains(binding) && *verdict != Verdict::Absent {
                *verdict = Verdict::Run;
            }
        }
    }
}
