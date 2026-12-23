//! Shared test fixtures for the `programs` load adapter proofs.
#![cfg(test)]

use super::factory;
use crate::outbound::load::fixtures::fake;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{
    LoadBuildIdentity, LoadGroup, LoadGroupKey, LoadOutcome, LoadPackBytes, LoadPackFault,
    LoadPoint, LoadRule, PackCachePolicy, PackKeyBytes,
};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off, OutcomeName, PointName};
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::schema::RuleId;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::{
    LinkedLanguage, LoadRequest, LoadedRules, Programs, RelationSupply, Supply,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation, KindVocabulary,
    KindWord, LanguageName,
};
use ryo_ryoql::parse::types::RuleText;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Deterministic test key bytes for `(build, rule_ids, rule_texts, hosted, languages)` without
/// pulling domain codec concepts into the outbound adapter layer.
pub(super) fn test_group_key(build: &LoadBuildIdentity, group: &LoadGroup<'_>) -> PackKeyBytes {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(build.as_ref().as_bytes());
    bytes.push(0_u8);
    for pack in group.packs {
        for rule in pack.rules {
            bytes.extend_from_slice(rule.rule.to_string().as_bytes());
            bytes.push(0_u8);
            if let RuleText::Written(text) = rule.text {
                let raw: &str = text.as_ref();
                bytes.extend_from_slice(raw.as_bytes());
            }
            bytes.push(0_u8);
        }
    }
    for rel in group.hosted {
        bytes.extend_from_slice(rel.name.as_ref().as_bytes());
        bytes.push(0_u8);
    }
    for lang in group.languages {
        bytes.extend_from_slice(lang.vocabulary.language.as_ref().as_bytes());
        bytes.push(0_u8);
    }
    PackKeyBytes(bytes)
}

/// Deterministic test frame format `[32B key] [build bytes]` for adapter-level hit/miss/corrupt proofs.
pub(super) fn test_encode(
    build: &LoadBuildIdentity,
    key: LoadGroupKey,
    _programs: &Programs,
) -> LoadPackBytes {
    let mut bytes = Vec::with_capacity(32_usize + build.as_ref().len());
    bytes.extend_from_slice(&key.0);
    bytes.extend_from_slice(build.as_ref().as_bytes());
    LoadPackBytes(bytes)
}

/// Validates the test frame format and restores an empty refusal-free `Programs`.
pub(super) fn test_decode(
    raw: &LoadPackBytes,
    build: &LoadBuildIdentity,
    key: LoadGroupKey,
) -> Result<Programs, LoadPackFault> {
    let Some((stored_key, stored_build)) = raw.0.split_at_checked(32_usize) else {
        return Err(LoadPackFault::TooShort);
    };
    if stored_key != key.0.as_slice() {
        return Err(LoadPackFault::KeyMismatch);
    }
    if stored_build != build.as_ref().as_bytes() {
        return Err(LoadPackFault::BuildMismatch);
    }
    Ok(fake::empty_loaded_rules().programs)
}

/// Compose an uncached [`LoadOutboundPort`] wrapping `loader` and `kit`.
pub(super) fn uncached_adapter<L, I>(loader: L, kit: I) -> impl LoadOutboundPort
where
    L: LoadServicePort,
    I: Instruments,
{
    factory::new(
        move |request| loader.load(request),
        PackCachePolicy::Disabled,
        |_build, _group| PackKeyBytes(Vec::new()),
        |_build, _key, _programs| Err(LoadPackFault::InvalidPayload),
        |_frame, _build, _key| Err(LoadPackFault::InvalidPayload),
        kit,
    )
}

/// Compose a cached [`LoadOutboundPort`] wired with deterministic adapter-test codec closures.
pub(super) fn cached_adapter<L, I>(
    loader: L,
    policy: PackCachePolicy,
    key_calls: Arc<AtomicUsize>,
    kit: I,
) -> impl LoadOutboundPort
where
    L: LoadServicePort,
    I: Instruments,
{
    factory::new(
        move |request| loader.load(request),
        policy,
        move |build, group| {
            let _prev = key_calls.fetch_add(1_usize, Ordering::SeqCst);
            test_group_key(build, group)
        },
        |build, key, programs| Ok(test_encode(build, key, programs)),
        |raw, build, key| test_decode(&raw, build, key),
        kit,
    )
}

/// Captured hosted relation names and rule ordinals from one forwarded `LoadRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SeenGroup {
    /// Hosted relation names forwarded in this group.
    pub(super) hosted: Vec<String>,
    /// Rule ordinals forwarded in this group.
    pub(super) ordinals: Vec<RuleOrdinal>,
}

/// Local mock of [`LoadServicePort`] recording each forwarded group's hosted names and ordinals.
#[derive(Clone, Default)]
pub(super) struct MockLoad {
    /// Captured groups in call order.
    pub(super) seen: Arc<Mutex<Vec<SeenGroup>>>,
}

impl LoadServicePort for MockLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let hosted: Vec<String> = request
            .hosted
            .iter()
            .map(|rel| rel.name.as_ref().to_owned())
            .collect();
        let ordinals: Vec<RuleOrdinal> = request
            .packs
            .iter()
            .flat_map(|pack| pack.rules.iter().map(|rule| rule.ordinal))
            .collect();
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(SeenGroup { hosted, ordinals });
        fake::empty_loaded_rules()
    }
}

/// Counting wrapper around the real [`LoadServicePort`] to prove cache hits skip compilation.
pub(super) struct CountingRealLoad<L> {
    /// Underlying real compiler.
    inner: L,
    /// Number of times `LoadServicePort::load` was invoked.
    calls: Arc<AtomicUsize>,
}

impl<L: LoadServicePort> LoadServicePort for CountingRealLoad<L> {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        self.inner.load(request)
    }
}

/// Compose a counting wrapper over the same loading contract as the edge.
pub(super) fn counting_real_load() -> (impl LoadServicePort, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0_usize));
    (
        CountingRealLoad {
            inner: fake::real_loader(Off),
            calls: Arc::clone(&calls),
        },
        calls,
    )
}

/// Builds one single-column [`HostedRelation`] for forwarding tests.
pub(super) fn hosted_relation(name: &str, kind: HostKind) -> HostedRelation {
    HostedRelation {
        name: HostRelationName::from(String::from(name)),
        columns: vec![HostedColumn {
            name: HostColumnName::from(String::from("col")),
            kind,
        }],
    }
}

/// Builds a minimal linked language supporting `syntax-tree` with `entry` and `comment` kinds.
pub(super) fn sample_language() -> LinkedLanguage {
    LinkedLanguage {
        vocabulary: KindVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            language: LanguageName::from(String::from("sample")),
            kinds: vec![
                KindWord::from(String::from("entry")),
                KindWord::from(String::from("comment")),
            ],
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        supplies: vec![RelationSupply {
            relation: Relation::SyntaxTree,
            supply: Supply::Tree,
        }],
        declares: Vec::new(),
    }
}

/// Build one emitting rule at ordinal zero.
pub(super) fn single_kind_rule<'a>(
    rule_id: &'a RuleId,
    rule_text: &'a RuleText,
) -> [LoadRule<'a>; 1] {
    [LoadRule {
        rule: rule_id,
        role: RuleRole::Emits,
        text: rule_text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }]
}

/// Counts recorded occurrences of one outcome at `LoadPoint::Group`.
pub(super) fn group_outcome_count(recorder: &Recorder, outcome: LoadOutcome) -> u64 {
    let snapshot = recorder.snapshot().expect("snapshot succeeds");
    let point_name: &str = PointName::from(LoadPoint::Group).into();
    let outcome_name: &str = OutcomeName::from(outcome).into();
    snapshot
        .threads
        .values()
        .filter_map(|thread| thread.points.get(point_name))
        .filter_map(|point| point.outcomes.get(outcome_name))
        .copied()
        .sum()
}
