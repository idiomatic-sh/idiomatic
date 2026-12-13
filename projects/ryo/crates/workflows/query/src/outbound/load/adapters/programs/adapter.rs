//! [`LoadPort`] adapter forwarding each group in order to `ryo_programs::Load`, with optional
//! fail-closed on-disk `.ryopack` caching.

use super::concepts::program_codec::service::ProgramCodec;
use super::schemas::{DecodePack as _, encode_pack};
use super::types::{PackCacheState, PackFrameBytes, PackGroupKey};
use super::writer::{read_pack_bytes, remove_pack_file, resolve_pack_build, write_pack_atomic};
use crate::outbound::load::interface::LoadPort;
use crate::outbound::load::types::{
    LoadCount, LoadGroup, LoadGroups, LoadOutcome, LoadPoint, PackBuildIdentity, PackCachePolicy,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_programs::{Load, LoadRequest, LoadedRules, PackSource, RuleSource};

/// Derive the address a persisted group must match on both reads and writes.
pub(in crate::outbound::load) trait PackKey: Send + Sync {
    /// The same measurement kit type as the load adapter.
    type Instruments: Instruments;

    /// Hash the build identity and every input affecting compilation of this group.
    #[must_use = "use the computed key to address and verify the pack"]
    fn compute_group_key(&self, build: &PackBuildIdentity, group: &LoadGroup<'_>) -> PackGroupKey;
}

/// Adapter wrapping `ryo_programs::Load` to lower each compatible group in order, optionally
/// caching refusal-free compiled [`ryo_programs::Programs`] on disk as `.ryopack` files.
#[derive(Debug)]
pub(crate) struct LoadProgramsAdapter<L, I, C> {
    /// Underlying `ryo_programs::Load` collaborator.
    loader: L,
    /// Cache policy state. The uncached adapter stores `()`, the cached adapter holds the resolved state when available.
    cache: C,
    /// Injected measurement kit.
    instruments: I,
}

impl<L, I: Instruments> LoadProgramsAdapter<L, I, ()> {
    /// Builds a `programs` load adapter over `loader` and `instruments` with on-disk caching disabled.
    #[must_use = "use the constructed programs load adapter as a LoadPort"]
    pub(in crate::outbound::load) const fn new(loader: L, instruments: I) -> Self {
        Self {
            loader,
            cache: (),
            instruments,
        }
    }
}

impl<L, I: Instruments, K: PackKey<Instruments = I>, P: ProgramCodec<Instruments = I>>
    LoadProgramsAdapter<L, I, Option<PackCacheState<K, P>>>
{
    /// Builds a `programs` load adapter with a configurable on-disk `.ryopack` cache policy.
    ///
    /// When `policy` is `Disabled`, or when its build identity cannot be resolved, caching degrades
    /// cleanly to uncached loading.
    #[must_use = "use the constructed programs load adapter as a LoadPort"]
    pub(in crate::outbound::load) fn with_cache(
        loader: L,
        policy: PackCachePolicy,
        keys: K,
        codec: P,
        instruments: I,
    ) -> Self {
        let cache = match policy {
            PackCachePolicy::Disabled => None,
            PackCachePolicy::Enabled(loc) => {
                resolve_pack_build(&loc.build).map(|build| PackCacheState {
                    keys,
                    codec,
                    directory: loc.directory,
                    build,
                })
            }
        };
        Self {
            loader,
            cache,
            instruments,
        }
    }
}

/// Lowers one [`LoadGroup`] through `loader`.
fn load_uncached<L>(loader: &L, group: &LoadGroup<'_>) -> LoadedRules
where
    L: Load,
{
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
    loader.load(request)
}

impl<L: Load, I: Instruments> LoadPort for LoadProgramsAdapter<L, I, ()> {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        self.load_groups(groups, |group, _point| load_uncached(&self.loader, group))
    }
}

impl<L: Load, I: Instruments, K: PackKey<Instruments = I>, P: ProgramCodec<Instruments = I>>
    LoadPort for LoadProgramsAdapter<L, I, Option<PackCacheState<K, P>>>
{
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        self.load_groups(groups, |group, group_point| {
            if let Some(cache) = &self.cache {
                let key = cache.keys.compute_group_key(&cache.build, group);
                let (hit, corrupt_on_disk) = match read_pack_bytes(&cache.directory, key) {
                    Ok(raw) => match cache.codec.decode_pack(raw, &cache.build, key) {
                        Ok(programs) => (Some(programs), false),
                        Err(_err) => (None, true),
                    },
                    Err(_err) => (None, false),
                };
                if let Some(programs) = hit {
                    self.instruments
                        .outcome(group_point, OutcomeName::from(LoadOutcome::Hit));
                    LoadedRules {
                        programs,
                        refused: Vec::new(),
                    }
                } else {
                    let compiled = load_uncached(&self.loader, group);
                    if compiled.refused.is_empty()
                        && let Ok(payload) = cache.codec.encode_programs_payload(&compiled.programs)
                        && let Some(encoded) = encode_pack(&cache.build, key, payload)
                    {
                        write_pack_atomic(
                            &cache.directory,
                            key,
                            PackFrameBytes(encoded.0.as_slice()),
                        );
                    } else if corrupt_on_disk {
                        remove_pack_file(&cache.directory, key);
                    } else {
                        // Refused groups are not persisted and had no stale pack file to remove.
                    }
                    self.instruments
                        .outcome(group_point, OutcomeName::from(LoadOutcome::Miss));
                    compiled
                }
            } else {
                load_uncached(&self.loader, group)
            }
        })
    }
}

impl<L, I: Instruments, C> LoadProgramsAdapter<L, I, C> {
    /// Record the same group boundaries for either cache configuration.
    fn load_groups(
        &self,
        groups: LoadGroups<'_>,
        load: impl Fn(&LoadGroup<'_>, PointName) -> LoadedRules,
    ) -> Vec<LoadedRules> {
        let envelope_point = PointName::from(LoadPoint::Groups);
        let envelope_start = self.instruments.enter(envelope_point);

        let mut results = Vec::with_capacity(groups.groups.len());
        let group_point = PointName::from(LoadPoint::Group);

        for group in groups.groups {
            let group_start = self.instruments.enter(group_point);
            let loaded = load(group, group_point);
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

/// Extract a portable snapshot before writing a compiled group.
pub(in crate::outbound::load) trait SnapshotPrograms:
    Send + Sync
{
    /// Recorder shared with the payload codec.
    type Instruments: Instruments;
    /// Snapshot only persistable programs.
    fn snapshot_programs(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<ryo_programs::ProgramsSnapshot, ryo_programs::ProgramsSnapshotFault>;
}

impl<I: Instruments> SnapshotPrograms for ryo_programs::ProgramSnapshots<I> {
    type Instruments = I;
    fn snapshot_programs(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<ryo_programs::ProgramsSnapshot, ryo_programs::ProgramsSnapshotFault> {
        self.snapshot_programs(programs)
    }
}
