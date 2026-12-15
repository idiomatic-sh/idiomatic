//! [`LoadOutboundPort`] adapter forwarding each group in order to `ryo_programs::load::interface::LoadServicePort`, with optional
//! fail-closed on-disk `.ryopack` caching.

use super::concepts::frame_codec::service::FrameCodec;
use super::concepts::pack_key::service::PackKey;
use super::types::{PackCacheState, PackFrameBytes};
use super::writer::{read_pack_bytes, remove_pack_file, write_pack_atomic};
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{
    LoadCount, LoadGroup, LoadGroups, LoadOutcome, LoadPoint, PackCachePolicy,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_programs::{
    LoadRequest, LoadedRules, PackSource, RuleSource, load::interface::LoadServicePort,
};

/// Adapter wrapping `ryo_programs::load::interface::LoadServicePort` to lower each compatible group in order, optionally
/// caching refusal-free compiled [`ryo_programs::Programs`] on disk as `.ryopack` files.
#[derive(Debug)]
pub(super) struct LoadProgramsAdapter<L, I, C> {
    /// Underlying `ryo_programs::load::interface::LoadServicePort` collaborator.
    loader: L,
    /// Cache policy state. The uncached adapter stores `()`, the cached adapter holds the resolved state when available.
    cache: C,
    /// Injected measurement kit.
    instruments: I,
}

impl<L: LoadServicePort, I, C> LoadProgramsAdapter<L, I, C> {
    /// Bind the chosen loader, cache state and measurement kit.
    pub(super) const fn new(loader: L, cache: C, instruments: I) -> Self {
        Self {
            loader,
            cache,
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
        self.loader.load(request)
    }
}

impl<K, E> PackCacheState<K, E> {
    /// Resolve the configured build once. An unavailable identity disables persistence.
    pub(in crate::outbound::load) fn resolve(
        policy: PackCachePolicy,
        keys: K,
        codec: E,
    ) -> Option<Self> {
        let PackCachePolicy::Enabled(location) = policy else {
            return None;
        };
        let build = super::writer::resolve_pack_build(&location.build)?;
        Some(Self {
            keys,
            codec,
            directory: location.directory,
            build,
        })
    }
}

/// Resolves each group once, compiling it only on a cache miss or when storage is disabled.
pub(crate) trait GroupCacheServicePort<I>: Send + Sync {
    /// Return the compiled rules and the outcome of any cache lookup.
    fn resolve(
        &self,
        group: &LoadGroup<'_>,
        compile: impl FnOnce(&LoadGroup<'_>) -> LoadedRules,
    ) -> (LoadedRules, Option<LoadOutcome>);
}

impl<I> GroupCacheServicePort<I> for () {
    fn resolve(
        &self,
        group: &LoadGroup<'_>,
        compile: impl FnOnce(&LoadGroup<'_>) -> LoadedRules,
    ) -> (LoadedRules, Option<LoadOutcome>) {
        (compile(group), None)
    }
}

impl<I: Instruments, K: PackKey<Instruments = I>, P: FrameCodec<Instruments = I>>
    GroupCacheServicePort<I> for Option<PackCacheState<K, P>>
{
    fn resolve(
        &self,
        group: &LoadGroup<'_>,
        compile: impl FnOnce(&LoadGroup<'_>) -> LoadedRules,
    ) -> (LoadedRules, Option<LoadOutcome>) {
        let Some(cache) = self else {
            return (compile(group), None);
        };
        let key = cache
            .keys
            .compute_group_key(P::VERSION, &cache.build, group);
        let (hit, corrupt_on_disk) = match read_pack_bytes(&cache.directory, key) {
            Ok(raw) => match cache.codec.decode_pack(raw, &cache.build, key) {
                Ok(programs) => (Some(programs), false),
                Err(_err) => (None, true),
            },
            Err(_err) => (None, false),
        };
        if let Some(programs) = hit {
            return (
                LoadedRules {
                    programs,
                    refused: Vec::new(),
                },
                Some(LoadOutcome::Hit),
            );
        }
        let compiled = compile(group);
        if compiled.refused.is_empty()
            && let Ok(encoded) = cache
                .codec
                .encode_pack(&cache.build, key, &compiled.programs)
        {
            write_pack_atomic(&cache.directory, key, PackFrameBytes(encoded.0.as_slice()));
        } else if corrupt_on_disk {
            remove_pack_file(&cache.directory, key);
        } else {
            // Refused groups are not persisted and had no stale pack file to remove.
        }
        (compiled, Some(LoadOutcome::Miss))
    }
}

impl<L: LoadServicePort, I: Instruments, C: GroupCacheServicePort<I>> LoadOutboundPort
    for LoadProgramsAdapter<L, I, C>
{
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let envelope_point = PointName::from(LoadPoint::Groups);
        let envelope_start = self.instruments.enter(envelope_point);

        let mut results = Vec::with_capacity(groups.groups.len());
        let group_point = PointName::from(LoadPoint::Group);

        for group in groups.groups {
            let group_start = self.instruments.enter(group_point);
            let (loaded, outcome) = self.cache.resolve(group, |input| self.load_uncached(input));
            if let Some(outcome) = outcome {
                self.instruments
                    .outcome(group_point, OutcomeName::from(outcome));
            }
            self.instruments.leave(group_start, &[]);
            results.push(loaded);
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
        results
    }
}
