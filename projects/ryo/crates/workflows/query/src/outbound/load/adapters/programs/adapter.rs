//! [`LoadOutboundPort`] adapter forwarding each group in order to an injected loader closure, with
//! optional fail-closed on-disk `.ryopack` caching.

use super::schemas;
use super::types::{DiskCacheProbe, PackFrameBytes, ResolvedGroup, ResolvedPackCache};
use super::writer;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{
    LoadBuildIdentity, LoadCount, LoadGroup, LoadGroupKey, LoadGroups, LoadOutcome, LoadPackBytes,
    LoadPackFault, LoadPoint, PackKeyBytes,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_programs::load::types::{LoadRequest, LoadedRules, PackSource, Programs, RuleSource};

/// Adapter forwarding each compatible group in order, optionally caching refusal-free compiled
/// [`Programs`] on disk as `.ryopack` files.
#[derive(Debug)]
pub(super) struct LoadProgramsAdapter<L, K, E, D, I> {
    /// Underlying rule-pack compilation closure.
    loader: L,
    /// Optional resolved on-disk cache location and build identity.
    cache: Option<ResolvedPackCache>,
    /// Derives the canonical cache key for one `(LoadBuildIdentity, LoadGroup)`.
    key_of: K,
    /// Encodes and frames refusal-free compiled programs for persistence.
    encode: E,
    /// Validates and decodes persisted `.ryopack` frames back into programs.
    decode: D,
    /// Injected measurement kit.
    instruments: I,
}

impl<L, K, E, D, I> LoadProgramsAdapter<L, K, E, D, I>
where
    L: Fn(LoadRequest<'_>) -> LoadedRules + Send + Sync,
    K: Fn(&LoadBuildIdentity, &LoadGroup<'_>) -> PackKeyBytes + Send + Sync,
    E: Fn(&LoadBuildIdentity, LoadGroupKey, &Programs) -> Result<LoadPackBytes, LoadPackFault>
        + Send
        + Sync,
    D: Fn(LoadPackBytes, &LoadBuildIdentity, LoadGroupKey) -> Result<Programs, LoadPackFault>
        + Send
        + Sync,
    I: Instruments,
{
    /// Bind the loader, optional resolved cache, codec closures, and measurement kit.
    pub(super) const fn new(
        loader: L,
        cache: Option<ResolvedPackCache>,
        key_of: K,
        encode: E,
        decode: D,
        instruments: I,
    ) -> Self {
        Self {
            loader,
            cache,
            key_of,
            encode,
            decode,
            instruments,
        }
    }

    /// Lower a single cache miss through the bound program loader.
    fn load_uncached(&self, group: &LoadGroup<'_>) -> LoadedRules {
        let per_pack_rules: Vec<Vec<RuleSource<'_>>> = group
            .packs
            .iter()
            .map(|pack| {
                pack.rules
                    .iter()
                    .map(|rule| RuleSource {
                        rule: rule.rule,
                        role: rule.role,
                        text: rule.text,
                        parameters: rule.parameters,
                        observes: rule.observes,
                        ordinal: rule.ordinal,
                        tables: rule.tables,
                    })
                    .collect()
            })
            .collect();
        let packs: Vec<PackSource<'_>> = group
            .packs
            .iter()
            .zip(per_pack_rules.iter())
            .map(|(pack, rules)| PackSource {
                modules: pack.modules,
                rules: rules.as_slice(),
            })
            .collect();
        let request = LoadRequest {
            packs: packs.as_slice(),
            hosted: group.hosted,
            languages: group.languages,
        };
        (self.loader)(request)
    }

    /// Resolve one group, consulting and updating the on-disk `.ryopack` cache when active.
    fn resolve_group(&self, group: &LoadGroup<'_>) -> ResolvedGroup {
        let Some(cache) = &self.cache else {
            return ResolvedGroup {
                loaded: self.load_uncached(group),
                outcome: None,
            };
        };
        let canonical_key = (self.key_of)(&cache.build, group);
        let key = schemas::hash_canonical_key(canonical_key.0.as_slice());
        let probe = match writer::read_pack_bytes(&cache.directory, key) {
            Ok(raw) => match schemas::open_pack(raw)
                .and_then(|body| (self.decode)(body, &cache.build, key))
            {
                Ok(programs) => DiskCacheProbe::Hit(programs),
                Err(_err) => DiskCacheProbe::Corrupt,
            },
            Err(_err) => DiskCacheProbe::Absent,
        };
        if let DiskCacheProbe::Hit(programs) = probe {
            return ResolvedGroup {
                loaded: LoadedRules {
                    programs,
                    refused: Vec::new(),
                },
                outcome: Some(LoadOutcome::Hit),
            };
        }
        let compiled = self.load_uncached(group);
        if compiled.refused.is_empty()
            && let Ok(body) = (self.encode)(&cache.build, key, &compiled.programs)
            && let Ok(sealed) = schemas::seal_pack(&body)
        {
            writer::write_pack_atomic(&cache.directory, key, PackFrameBytes(sealed.0.as_slice()));
        } else if matches!(probe, DiskCacheProbe::Corrupt) {
            writer::remove_pack_file(&cache.directory, key);
        } else {
            // Refused groups are not persisted and had no stale pack file to remove.
        }
        ResolvedGroup {
            loaded: compiled,
            outcome: Some(LoadOutcome::Miss),
        }
    }
}

impl<L, K, E, D, I> LoadOutboundPort for LoadProgramsAdapter<L, K, E, D, I>
where
    L: Fn(LoadRequest<'_>) -> LoadedRules + Send + Sync,
    K: Fn(&LoadBuildIdentity, &LoadGroup<'_>) -> PackKeyBytes + Send + Sync,
    E: Fn(&LoadBuildIdentity, LoadGroupKey, &Programs) -> Result<LoadPackBytes, LoadPackFault>
        + Send
        + Sync,
    D: Fn(LoadPackBytes, &LoadBuildIdentity, LoadGroupKey) -> Result<Programs, LoadPackFault>
        + Send
        + Sync,
    I: Instruments,
{
    fn load(&self, groups: LoadGroups<'_>) -> crate::outbound::load::types::LoadedRuleGroups {
        let envelope_point = PointName::from(LoadPoint::Groups);
        let envelope_start = self.instruments.enter(envelope_point);

        let mut results = Vec::with_capacity(groups.groups.len());
        let group_point = PointName::from(LoadPoint::Group);

        for group in groups.groups {
            let group_start = self.instruments.enter(group_point);
            let resolved = self.resolve_group(group);
            if let Some(outcome) = resolved.outcome {
                self.instruments
                    .outcome(group_point, OutcomeName::from(outcome));
            }
            self.instruments.leave(group_start, &[]);
            results.push(resolved.loaded);
        }

        let outcome = if results.is_empty() {
            LoadOutcome::Empty
        } else {
            LoadOutcome::Loaded
        };
        self.instruments
            .outcome(envelope_point, OutcomeName::from(outcome));
        let counts = [MeasurementCount {
            name: CountName::from(LoadCount::Groups),
            value: CountAmount::from(u64::try_from(results.len()).unwrap_or(u64::MAX)),
        }];
        self.instruments.leave(envelope_start, &counts);
        crate::outbound::load::types::LoadedRuleGroups(results)
    }
}
