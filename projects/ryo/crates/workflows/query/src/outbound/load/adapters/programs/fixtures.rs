//! Shared test fixtures and codec composition helpers for the `programs` load adapter proofs.
#![cfg(test)]

use super::concepts::call_args_codec::factory as call_args_codec_factory;
use super::concepts::call_codec::factory as call_codec_factory;
use super::concepts::frame_codec::factory as frame_codec_factory;
use super::concepts::frame_codec::interface::FrameCodecServicePort;
use super::concepts::operator_codec::factory as operator_codec_factory;
use super::concepts::pack_key::factory as pack_key_factory;
use super::concepts::pack_key::interface::PackKeyServicePort;
use super::concepts::pack_relations::interface::PackRelationsServicePort;
use super::concepts::pack_wire::factory as pack_wire_factory;
use super::concepts::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::concepts::prefix_codec::factory as prefix_codec_factory;
use super::concepts::prefix_pattern_codec::factory as prefix_pattern_codec_factory;
use super::concepts::prepared_codec::factory as prepared_codec_factory;
use super::concepts::program_codec::factory as program_codec_factory;
use super::concepts::program_codec::interface::ProgramCodecServicePort;
use super::concepts::step_codec::factory as step_codec_factory;
use super::factory;
use super::types::{PackDecodeFault, PackVersion, VersionLabel};
use super::writer;
use crate::outbound::load::fixtures::fake;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{
    EncodedPack, LoadGroup, LoadGroups, LoadOutcome, LoadPoint, LoadRule, PackBuild,
    PackBuildIdentity, PackCacheDirectory, PackCacheLocation, PackCachePolicy, PackFrameFault,
    PackGroupKey,
};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off, OutcomeName, PointName};
use ryo_operators::prepare::types::{PreparedProgram, RuleOrdinal};
use ryo_operators::snapshot::errors::PreparedRestoreFault;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_operators::snapshot::types::PreparedSnapshot;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::schema::RuleId;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::{
    LinkedLanguage, LoadRequest, LoadedRules, ProgramAdmissionView, ProgramBasesView,
    ProgramEmitView, Programs, RelationSupply, Supply,
};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::program_snapshot::types::{
    ProgramsRestoreFault, ProgramsSnapshot, ProgramsSnapshotFault,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation, KindVocabulary,
    KindWord, LanguageName,
};
use ryo_ryoql::parse::types::RuleText;
use ryo_table::table::types::Count;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Published v1 format, pinned independently of the chosen encoder.
pub(super) const V1: PackVersion = PackVersion {
    frame: VersionLabel(*b"RYPK\x01"),
    payload: VersionLabel(*b"PROG1"),
};

/// Compose the full binary [`ProgramCodecServicePort`] stack for `catalog`, `snapshots`, and `kit`.
pub(super) fn program_codec<C, X, I>(
    catalog: C,
    snapshots: X,
    kit: I,
) -> impl ProgramCodecServicePort<Instruments = I> + Clone
where
    C: PackRelationsServicePort + Clone,
    X: ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone,
    I: Instruments,
{
    let wire = pack_wire_factory::new(kit.clone());
    let operators = operator_codec_factory::new(wire.clone(), catalog, kit.clone());
    let arguments = call_args_codec_factory::new(wire.clone(), operators.clone(), kit.clone());
    let calls = call_codec_factory::new(wire.clone(), operators.clone(), arguments, kit.clone());
    let steps = step_codec_factory::new(wire.clone(), operators.clone(), kit.clone());
    let patterns = prefix_pattern_codec_factory::new(wire.clone(), operators.clone(), kit.clone());
    let prefixes =
        prefix_codec_factory::new(wire.clone(), operators.clone(), patterns, kit.clone());
    let plans = prepared_codec_factory::new(
        wire.clone(),
        operators.clone(),
        calls.clone(),
        steps,
        prefixes,
        kit.clone(),
    );
    program_codec_factory::new(wire, operators, calls, plans, snapshots, kit)
}

/// Compose the full [`FrameCodecServicePort`] stack for `catalog`, `snapshots`, and `kit`.
pub(super) fn frame_codec<C, X, I>(
    catalog: C,
    snapshots: X,
    kit: I,
) -> impl FrameCodecServicePort<Instruments = I>
where
    C: PackRelationsServicePort + Clone,
    X: ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone,
    I: Instruments,
{
    let payload = program_codec(catalog, snapshots.clone(), kit.clone());
    frame_codec_factory::new(
        payload,
        move |snapshot| snapshots.restore_programs(snapshot),
        kit,
    )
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
        |_build, _group| PackGroupKey([0_u8; 32]),
        |_build, _key, _programs| Err(PackFrameFault::InvalidPayload),
        |_frame, _build, _key| Err(PackFrameFault::InvalidPayload),
        kit,
    )
}

/// Compose a `.ryopack`-cached [`LoadOutboundPort`] backed by the canonical blake3 codecs.
pub(super) fn cached_adapter<L, C, X, I>(
    loader: L,
    catalog: C,
    snapshots: X,
    policy: PackCachePolicy,
    kit: I,
) -> impl LoadOutboundPort
where
    L: LoadServicePort,
    C: PackRelationsServicePort + Clone,
    X: ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone,
    I: Instruments,
{
    let keys = pack_key_factory::new(catalog.clone(), fake::shared_catalog(Off), kit.clone());
    let frame = Arc::new(frame_codec(catalog, snapshots, kit.clone()));
    let frame_decode = Arc::clone(&frame);
    let version = frame_version(&*frame);
    factory::new(
        move |request| loader.load(request),
        policy,
        move |build, group| keys.compute_group_key(version, build, group),
        move |build, key, programs| frame.encode_pack(build, key, programs),
        move |raw, build, key| frame_decode.decode_pack(raw, build, key),
        kit,
    )
}

/// Read the `VERSION` constant from a [`FrameCodecServicePort`] value.
pub(super) const fn frame_version<F: FrameCodecServicePort>(_codec: &F) -> PackVersion {
    F::VERSION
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

/// Read the number of completed key lookups from the current worker's recorder.
pub(super) fn key_calls(recorder: &Recorder) -> Option<u64> {
    let snapshot = recorder.snapshot().expect("balanced cache spans");
    let worker = snapshot
        .threads
        .get(&std::thread::current().id())
        .expect("recorded load");
    worker
        .points
        .get("ryo_query::outbound::load::adapters::programs::concepts::pack_key::service::compute_group_key")
        .map(|point| point.calls)
}

/// A test format that requires a trailer after the ordinary binary payload.
pub(super) struct MarkedPayload<P>(pub(super) P);

impl<P: ProgramCodecServicePort> ProgramCodecServicePort for MarkedPayload<P> {
    type Instruments = P::Instruments;
    const PAYLOAD_VERSION: [u8; 5] = *b"TEST2";

    fn encode_programs_payload(
        &self,
        programs: &Programs,
    ) -> Result<WireOwnedBytes, PackFrameFault> {
        let mut payload = self.0.encode_programs_payload(programs)?;
        payload.0.extend_from_slice(b"alternate-payload");
        Ok(payload)
    }

    fn decode_programs_payload(
        &self,
        raw: WireBytes<'_>,
    ) -> Result<ProgramsSnapshot, PackDecodeFault> {
        let bytes = raw
            .0
            .strip_suffix(b"alternate-payload")
            .ok_or(PackDecodeFault::InvalidPayload)?;
        self.0.decode_programs_payload(WireBytes(bytes))
    }
}

/// A test envelope that requires an outer marker before the checksummed frame.
pub(super) struct MarkedFrame<F>(pub(super) F);

impl<F: FrameCodecServicePort> FrameCodecServicePort for MarkedFrame<F> {
    type Instruments = F::Instruments;
    const VERSION: PackVersion = PackVersion {
        frame: VersionLabel(*b"TEST1"),
        payload: F::VERSION.payload,
    };

    fn encode_pack(
        &self,
        build: &PackBuildIdentity,
        group_key: PackGroupKey,
        programs: &Programs,
    ) -> Result<EncodedPack, PackFrameFault> {
        let mut frame = self.0.encode_pack(build, group_key, programs)?;
        frame.0.insert(0, 0xA5);
        Ok(frame)
    }

    fn decode_pack(
        &self,
        mut frame: EncodedPack,
        expected_build: &PackBuildIdentity,
        expected_key: PackGroupKey,
    ) -> Result<Programs, PackFrameFault> {
        if frame.0.first() != Some(&0xA5) {
            return Err(PackFrameFault::InvalidHeader);
        }
        let marker = frame.0.remove(0);
        assert_eq!(marker, 0xA5);
        self.0.decode_pack(frame, expected_build, expected_key)
    }
}

/// Give a second cache namespace to the same build and group.
pub(super) struct AlternateKeys<K>(pub(super) K);

impl<K: PackKeyServicePort> PackKeyServicePort for AlternateKeys<K> {
    type Instruments = K::Instruments;

    fn compute_group_key(
        &self,
        version: PackVersion,
        build: &PackBuildIdentity,
        group: &LoadGroup<'_>,
    ) -> PackGroupKey {
        let canonical = self.0.compute_group_key(version, build, group);
        PackGroupKey(canonical.0.map(|byte| !byte))
    }
}

/// Put every relation beyond the canonical range, forcing two-byte wire ordinals.
#[derive(Clone, Copy)]
pub(super) struct OffsetRelations<const BASE: usize>;

impl<const BASE: usize> PackRelationsServicePort for OffsetRelations<BASE> {
    fn ordinal(&self, relation: Relation) -> Count {
        Count::from(usize::from(fake::shared_catalog(Off).ordinal(relation)) + BASE)
    }

    fn relation_at(&self, ordinal: Count) -> Option<Relation> {
        fake::shared_catalog(Off).relation_at(Count::from(usize::from(ordinal).checked_sub(BASE)?))
    }
}

/// The tree and child relations collide at the child's valid ordinal.
#[derive(Clone, Copy)]
pub(super) struct CollidingRelations;

impl PackRelationsServicePort for CollidingRelations {
    fn ordinal(&self, relation: Relation) -> Count {
        if relation == Relation::SyntaxTree {
            fake::shared_catalog(Off).ordinal(Relation::SyntaxChild)
        } else {
            fake::shared_catalog(Off).ordinal(relation)
        }
    }

    fn relation_at(&self, ordinal: Count) -> Option<Relation> {
        fake::shared_catalog(Off).relation_at(ordinal)
    }
}

/// Observe substitutions independently of the production recorder.
#[derive(Clone)]
pub(super) struct ConversionProbe<T> {
    /// Real conversion behind the selected probe.
    inner: T,
    /// Snapshot requests made by the cache.
    writes: Arc<AtomicUsize>,
    /// Restore requests made by the cache.
    reads: Arc<AtomicUsize>,
}

impl<T> ConversionProbe<T> {
    /// Wrap a real snapshot service so read and write invocations are counted.
    pub(super) fn new(inner: T) -> Self {
        Self {
            inner,
            writes: Arc::default(),
            reads: Arc::default(),
        }
    }

    /// Assert that exactly one snapshot write and one restore read occurred.
    pub(super) fn check(&self) {
        assert_eq!(self.writes.load(Ordering::SeqCst), 1);
        assert_eq!(self.reads.load(Ordering::SeqCst), 1);
    }
}

impl<T: SnapshotServicePort> SnapshotServicePort for ConversionProbe<T> {
    fn snapshot_prepared(&self, program: &PreparedProgram) -> PreparedSnapshot {
        let _previous = self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.snapshot_prepared(program)
    }

    fn restore_prepared(
        &self,
        snapshot: PreparedSnapshot,
    ) -> Result<PreparedProgram, PreparedRestoreFault> {
        let _previous = self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.restore_prepared(snapshot)
    }
}

impl<T: ProgramSnapshotServicePort> ProgramSnapshotServicePort for ConversionProbe<T> {
    type Instruments = T::Instruments;

    fn snapshot_programs(
        &self,
        programs: &Programs,
    ) -> Result<ProgramsSnapshot, ProgramsSnapshotFault> {
        let _previous = self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.snapshot_programs(programs)
    }

    fn restore_programs(
        &self,
        snapshot: ProgramsSnapshot,
    ) -> Result<Programs, ProgramsRestoreFault> {
        let _previous = self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.restore_programs(snapshot)
    }
}

/// An invalid ordinal must fail every active encoder without discarding the compilation.
pub(super) fn check_ordinal_failure<C>(catalog: C, group: LoadGroup<'_>, build: &PackBuildIdentity)
where
    C: PackRelationsServicePort + Copy + Send + Sync,
{
    let dir = tempfile::tempdir().expect("invalid ordinal cache");
    let (loader, calls) = counting_real_load();
    let recorder = Recorder::default();
    let adapter = cached_adapter(
        loader,
        catalog,
        fake::snapshots_for(recorder.clone()),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: PackCacheDirectory::from(dir.path().to_path_buf()),
            build: PackBuild::Explicit(build.clone()),
        }),
        recorder.clone(),
    );
    let result = adapter.load(LoadGroups { groups: &[group] });
    assert!(result[0].refused.is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(fs::read_dir(dir.path()).expect("cache").next().is_none());
    let snapshot = recorder.snapshot().expect("completed failed encode");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    for label in [
        "ryo_query::outbound::load::adapters::programs::concepts::frame_codec::service::encode_pack",
        "ryo_query::outbound::load::adapters::programs::concepts::program_codec::service::encode_programs_payload",
        "ryo_query::outbound::load::adapters::programs::concepts::prepared_codec::service::enc_prepared",
    ] {
        let point = &points[label];
        assert_eq!(point.calls, 1, "{label}");
        assert_eq!(point.outcomes.get("Failed"), Some(&1), "{label}");
        assert_eq!(point.outcomes.get("Succeeded"), None, "{label}");
    }
    let invalid = program_codec(catalog, fake::snapshots_for(Off), Off);
    assert_eq!(
        invalid.encode_programs_payload(&result[0].programs),
        Err(PackFrameFault::InvalidOrdinal)
    );
}

/// A real compilation using the selected numbering must survive a cache hit.
/// Reading its payload with the ordinary catalog must instead reject its ordinals.
pub(super) fn check_catalog_wiring(group: LoadGroup<'_>, build: &PackBuildIdentity) {
    let dir = tempfile::tempdir().expect("catalog directory");
    let directory = PackCacheDirectory::from(dir.path().to_path_buf());
    let (loader, calls) = counting_real_load();
    let adapter = cached_adapter(
        loader,
        OffsetRelations::<32768>,
        fake::snapshots_for(Off),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: directory.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        Off,
    );
    let key = pack_key_factory::new(OffsetRelations::<32768>, fake::shared_catalog(Off), Off)
        .compute_group_key(V1, build, &group);
    let canonical =
        pack_key_factory::new(fake::shared_catalog(Off), fake::shared_catalog(Off), Off)
            .compute_group_key(V1, build, &group);
    assert_ne!(key, canonical);
    let first = adapter.load(LoadGroups { groups: &[group] });
    let bytes =
        fs::read(writer::pack_file_path(&directory, key)).expect("key uses selected catalog");
    assert!(!writer::pack_file_path(&directory, canonical).exists());
    let ordinary = frame_codec(fake::shared_catalog(Off), fake::snapshots_for(Off), Off);
    assert!(matches!(
        ordinary.decode_pack(EncodedPack(bytes), build, key),
        Err(PackFrameFault::InvalidDomain)
    ));
    let second = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let ordinal = RuleOrdinal::from(0_u32);
    assert_eq!(
        ProgramBasesView::from((&first[0].programs, ordinal))
            .0
            .expect("admitted"),
        ProgramBasesView::from((&second[0].programs, ordinal))
            .0
            .expect("admitted")
    );
}

/// The first cache miss extracts one plan and subsequent hits only restore its bytes.
pub(super) fn assert_single_snapshot(recorder: &Recorder, lookups: u64) {
    assert_eq!(key_calls(recorder), Some(lookups));
    let snapshot = recorder.snapshot().expect("cache measurements");
    let calls = |point: &str| {
        snapshot
            .threads
            .values()
            .filter_map(|thread| thread.points.get(point))
            .map(|entry| entry.calls)
            .sum::<u64>()
    };
    assert_eq!(
        calls("ryo_operators::snapshot::service::snapshot_prepared"),
        1
    );
    assert_eq!(
        calls("ryo_operators::prepare::concepts::prefix_snapshot::service::snapshot_prefix"),
        1
    );
    assert_eq!(
        calls("ryo_operators::prepare::concepts::step_snapshot::service::snapshot_nodes"),
        1
    );
    assert_eq!(
        calls("ryo_programs::load::concepts::snapshot::service::snapshot_programs"),
        1
    );
    for restore in [
        "ryo_programs::load::concepts::snapshot::service::restore_programs",
        "ryo_operators::snapshot::service::restore_prepared",
        "ryo_operators::prepare::concepts::step_snapshot::service::restore_nodes",
        "ryo_operators::prepare::concepts::prefix_snapshot::service::restore_prefix",
    ] {
        assert_eq!(
            calls(restore),
            lookups.checked_sub(1).expect("initial lookup"),
            "{restore}"
        );
    }
}

/// One good hit and a corrupt frame must be distinguishable in the same recording.
pub(super) fn check_read_outcomes(recorder: &Recorder) {
    let recording = recorder.snapshot().expect("all frame reads finished");
    let points = &recording.threads[&std::thread::current().id()].points;
    let point = &points["ryo_query::outbound::load::adapters::programs::concepts::frame_codec::service::decode_pack"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 1);
}

/// Compare the canonical address and bytes against the historical capture.
pub(super) fn check_captured_frame(cache_dir: &PackCacheDirectory, pack_path: &Path) -> Vec<u8> {
    let expected = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/load/persisted");
    let address = fs::read_to_string(expected.join("key.txt")).expect("reference address");
    assert_eq!(
        pack_path,
        writer::packs_dir(cache_dir).join(format!("{}.ryopack", address.trim_end()))
    );
    let frame = fs::read(expected.join("frame.capture")).expect("reference frame");
    assert_eq!(fs::read(pack_path).expect("persisted pack"), frame);
    frame
}

/// Compare the executable rule projection recovered from the selected plan.
pub(super) fn check_rule_projection(first: &LoadedRules, second: &LoadedRules) {
    let ord = RuleOrdinal::from(0_u32);
    assert_eq!(
        ProgramAdmissionView::from((&second.programs, ord))
            .0
            .expect("admitted"),
        ProgramAdmissionView::from((&first.programs, ord))
            .0
            .expect("admitted")
    );
    assert_eq!(
        ProgramBasesView::from((&second.programs, ord))
            .0
            .expect("admitted"),
        ProgramBasesView::from((&first.programs, ord))
            .0
            .expect("admitted")
    );
    assert_eq!(
        ProgramEmitView::from((&second.programs, ord))
            .0
            .expect("admitted"),
        ProgramEmitView::from((&first.programs, ord))
            .0
            .expect("admitted")
    );
}
