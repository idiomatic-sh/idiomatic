//! Contract, group-order forwarding, on-disk `.ryopack` cache, and instrumentation proofs for
//! `LoadProgramsAdapter`.

use super::concepts::frame_codec::service::{FrameCodec, FrameCodecService};
use super::concepts::operator_codec::service::PackRelations;
use super::concepts::pack_key::service::PackKey;
use super::concepts::pack_key::service::PackKeyService;
use super::concepts::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::concepts::program_codec::service::ProgramCodec;
use super::constants::{MAX_CACHED_PACKS, PACK_CHECKSUM_BYTES, PACK_FILE_EXTENSION};
use super::types::{EncodedPack, PackCacheState, PackFrameFault};
use super::types::{PackDecodeFault, PackGroupKey};
use super::types::{PackVersion, VersionLabel};
use super::writer::{pack_file_path, packs_dir};
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::load::factory::PackFormat;
use crate::outbound::load::factory::{programs as programs_factory, programs_with_blake3_cache};
use crate::outbound::load::fixtures::contract::check;
use crate::outbound::load::fixtures::fake::empty_loaded_rules;
use crate::outbound::load::fixtures::queries;
use crate::outbound::load::interface::LoadOutboundPort as _;
use crate::outbound::load::types::{
    LoadGroup, LoadGroups, LoadOutcome, LoadPack, LoadPoint, LoadRule, PackBuild,
    PackBuildIdentity, PackCacheDirectory, PackCacheLocation, PackCachePolicy,
};
use instrumentation::recording::Recorder;
use instrumentation::{Off, OutcomeName, PointName};
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    ExpansionService, KindCheckService,
    lower::types::LowerParts,
    lower::types::{RuleId, RuleRole, WrittenText},
};
use ryo_programs::ProgramSnapshots as _;
use ryo_programs::{
    LinkedLanguage, LoadRequest, LoadedRules, RelationSupply, Supply, admission, bases,
    load::interface::LoadServicePort, program_emit,
};

use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    catalog::types::Relation,
    description::types::{
        HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation, KindVocabulary,
        KindWord, LanguageName,
    },
};
use ryo_ryoql::ryo_ql_syntax::service::{modules, query_module_catalog_try_new};
use ryo_ryoql::{QueryText, QueryView, RuleText, RyoQlQuery, RyoQlSyntaxEnv, RyoQlSyntaxService};
use ryo_table::table::types::Count;
use std::fs::{OpenOptions, metadata, read, read_dir, write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tempfile::tempdir;

/// Published v1 format, pinned independently of the chosen encoder.
const V1: PackVersion = PackVersion {
    frame: VersionLabel(*b"RYPK\x01"),
    payload: VersionLabel(*b"PROG1"),
};

/// Captured hosted relation names and rule ordinals from one forwarded `LoadRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SeenGroup {
    /// Hosted relation names forwarded in this group.
    hosted: Vec<String>,
    /// Rule ordinals forwarded in this group.
    ordinals: Vec<RuleOrdinal>,
}

/// Local mock of `ryo_programs::load::interface::LoadServicePort` recording each forwarded group's hosted names and ordinals.
#[derive(Clone, Default)]
struct MockLoad {
    /// Captured groups in call order.
    seen: Arc<Mutex<Vec<SeenGroup>>>,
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
        empty_loaded_rules()
    }
}

/// Concrete `RyoQlSyntaxEnv` and merge session for real-loader adapter cache tests.
struct RealTestEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
}

impl RyoQlSyntaxEnv for RealTestEnv {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for RealTestEnv {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Counting wrapper around the real [`LoadServicePort`] to prove cache hits skip compilation.
struct CountingRealLoad<L> {
    /// Underlying real compiler.
    inner: L,
    /// Number of times `LoadServicePort::load` was invoked.
    calls: Arc<AtomicUsize>,
}

/// Compose a counting wrapper over the same loading contract as the edge.
fn counting_real_load(
    dictionaries: impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
) -> (impl LoadServicePort, Arc<AtomicUsize>) {
    let syntax = RyoQlSyntaxService::<RealTestEnv>::new(
        ryo_ryoql::ProgramTextService::new(
            ryo_ryoql::ProgramLineService::new(
                ryo_ryoql::QuerySyntaxService::new(ryo_ryoql::QueryTokensService::new(Off), Off),
                ryo_ryoql::QueryTokensService::new(Off),
                Off,
            ),
            ryo_ryoql::ProgramIdentityService::new(Off),
            Off,
        ),
        Off,
    );
    let parse = ryo_ryoql::factory::new(syntax, Off);
    let compare = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let lower = ryo_plan::factory::new(LowerParts {
        sessions: RealTestEnv {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: Off,
        },
        expand: {
            let arguments = ArgumentsService::new(Off);
            let parsers = ParsersService::new(arguments.clone(), Off);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), Off);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, Off);
            ExpansionService::new(CatalogService, operators, arguments, calls, Off)
        },
        kind_check: KindCheckService::new(CatalogService, compare.clone(), Off),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::new(Off).sessions(),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower();
    let prepare = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            compare,
            dictionaries.clone(),
            Off,
        ),
        dictionaries.clone(),
        Off,
    );
    let calls = Arc::new(AtomicUsize::new(0_usize));
    (
        CountingRealLoad {
            inner: ryo_programs::factory::new(
                parse,
                lower,
                prepare,
                TermsService,
                CatalogService,
                dictionaries,
                Off,
            ),
            calls: Arc::clone(&calls),
        },
        calls,
    )
}

impl<L: LoadServicePort> LoadServicePort for CountingRealLoad<L> {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        self.inner.load(request)
    }
}

/// Builds one single-column [`HostedRelation`] for forwarding tests.
fn hosted_relation(name: &str, kind: HostKind) -> HostedRelation {
    HostedRelation {
        name: HostRelationName::from(String::from(name)),
        columns: vec![HostedColumn {
            name: HostColumnName::from(String::from("col")),
            kind,
        }],
    }
}

/// Builds a minimal linked language supporting `syntax-tree` with `entry` and `comment` kinds.
fn sample_language() -> LinkedLanguage {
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

/// Counts recorded occurrences of one outcome at `LoadPoint::Group`.
fn group_outcome_count(recorder: &Recorder, outcome: LoadOutcome) -> u64 {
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

#[test]
fn passes_contract() {
    let adapter = super::factory::new(MockLoad::default(), (), NoopInstruments);
    check(&adapter);

    let built = programs_factory(MockLoad::default(), NoopInstruments);
    check(&built);

    let dir = tempdir().expect("tempdir");
    let cached = programs_with_blake3_cache(
        MockLoad::default(),
        CatalogService,
        snapshots_for(NoopInstruments),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: PackCacheDirectory::from(dir.path().to_path_buf()),
            build: PackBuild::Explicit(PackBuildIdentity::from(String::from("test-build"))),
        }),
        NoopInstruments,
    );
    check(&cached);
}

#[test]
fn forwards_groups_in_order_and_records_points() {
    let mock = MockLoad::default();
    let recorder = Recorder::default();
    let metered = programs_factory(mock.clone(), recorder.clone());

    let empty = metered.load(LoadGroups { groups: &[] });
    assert!(empty.is_empty());
    assert!(
        mock.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty(),
        "empty envelope must not invoke loader"
    );

    let dummy_query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select id from \"syntax-tree\";\nemit rows subject id key(id);",
    ))
    .expect("valid query");
    let catalog = modules(&dummy_query);
    let first_id =
        RuleId::try_from(WrittenText::from(String::from("rule-one"))).expect("valid rule id");
    let second_id =
        RuleId::try_from(WrittenText::from(String::from("rule-two"))).expect("valid rule id");
    let text = RuleText::Missing;
    let first_rules = [LoadRule {
        rule: &first_id,
        role: RuleRole::Emits,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let second_rules = [LoadRule {
        rule: &second_id,
        role: RuleRole::Observed,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(1_u32),
        tables: &[],
    }];
    let first_packs = [LoadPack {
        modules: catalog,
        rules: &first_rules,
    }];
    let second_packs = [LoadPack {
        modules: catalog,
        rules: &second_rules,
    }];
    let host_a = [hosted_relation("host_a", HostKind::Text)];
    let host_b = [hosted_relation("host_b", HostKind::Number)];
    let groups = [
        LoadGroup {
            packs: &first_packs,
            hosted: &host_a,
            languages: &[],
        },
        LoadGroup {
            packs: &second_packs,
            hosted: &host_b,
            languages: &[],
        },
    ];

    let loaded = metered.load(LoadGroups { groups: &groups });
    assert_eq!(loaded.len(), 2_usize);

    let captured = mock.seen.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(
        *captured,
        vec![
            SeenGroup {
                hosted: vec![String::from("host_a")],
                ordinals: vec![RuleOrdinal::from(0_u32)],
            },
            SeenGroup {
                hosted: vec![String::from("host_b")],
                ordinals: vec![RuleOrdinal::from(1_u32)],
            },
        ]
    );
    drop(captured);

    let snapshot = recorder.snapshot().expect("snapshot succeeds");
    let has_point = |point: LoadPoint| {
        let name: &str = PointName::from(point).into();
        snapshot
            .threads
            .values()
            .any(|thread| thread.points.contains_key(name))
    };
    assert!(has_point(LoadPoint::Groups));
    assert!(has_point(LoadPoint::Group));
}

/// Build one emitting rule at ordinal zero.
fn single_kind_rule<'a>(rule_id: &'a RuleId, rule_text: &'a RuleText) -> [LoadRule<'a>; 1] {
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

#[test]
fn project_and_file_inputs_have_distinct_programs() {
    let (loader, _) = counting_real_load(ryo_symbols::factory::new(Off));
    let adapter = programs_factory(loader, NoopInstruments);
    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
    let id = RuleId::try_from(WrittenText::from("scope".to_owned())).expect("rule id");
    let ordinal = RuleOrdinal::from(0_u32);
    for (descriptor, relation, subject) in [
        ("cross_file", "filesystem.file", "path"),
        ("filesystem.line-count", "filesystem.line-count", "lines"),
    ] {
        let text = RuleText::Written(QueryText::from(
            queries::real_ryoql_for_rule(descriptor)
                .expect("known descriptor")
                .to_owned(),
        ));
        let rules = single_kind_rule(&id, &text);
        let packs = [LoadPack {
            modules: &catalog,
            rules: &rules,
        }];
        let group = LoadGroup {
            packs: &packs,
            hosted: &[],
            languages: &[],
        };
        let results = adapter.load(LoadGroups { groups: &[group] });
        let [item] = results.as_slice() else {
            panic!("expected a single group")
        };
        assert!(item.refused.is_empty(), "{:?}", item.refused);
        assert!(
            matches!(bases(&item.programs, ordinal), [base] if base.name.as_ref() == relation),
            "{descriptor}"
        );
        assert_eq!(
            program_emit(&item.programs, ordinal).subject.as_ref(),
            subject
        );
        assert!(matches!(
            (
                descriptor,
                ryo_programs::program_cut(&item.programs, ordinal)
            ),
            (
                "cross_file",
                ryo_plan::partition::types::RuleCut::ProjectOnly
            ) | (
                "filesystem.line-count",
                ryo_plan::partition::types::RuleCut::FileLocal
            )
        ));
    }
}

/// A test format that requires a trailer after the ordinary binary payload.
struct MarkedPayload<P>(P);

impl<P: ProgramCodec> ProgramCodec for MarkedPayload<P> {
    type Instruments = P::Instruments;
    const PAYLOAD_VERSION: [u8; 5] = *b"TEST2";

    fn encode_programs_payload(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<WireOwnedBytes, PackFrameFault> {
        let mut payload = self.0.encode_programs_payload(programs)?;
        payload.0.extend_from_slice(b"alternate-payload");
        Ok(payload)
    }

    fn decode_programs_payload(
        &self,
        raw: WireBytes<'_>,
    ) -> Result<ryo_programs::ProgramsSnapshot, PackDecodeFault> {
        let bytes = raw
            .0
            .strip_suffix(b"alternate-payload")
            .ok_or(PackDecodeFault::InvalidPayload)?;
        self.0.decode_programs_payload(WireBytes(bytes))
    }
}

/// A test envelope that requires an outer marker before the checksummed frame.
struct MarkedFrame<F>(F);

impl<F: FrameCodec> FrameCodec for MarkedFrame<F> {
    type Instruments = F::Instruments;
    const VERSION: PackVersion = PackVersion {
        frame: VersionLabel(*b"TEST1"),
        payload: F::VERSION.payload,
    };

    fn encode_pack(
        &self,
        build: &PackBuildIdentity,
        group_key: PackGroupKey,
        programs: &ryo_programs::Programs,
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
    ) -> Result<ryo_programs::Programs, PackFrameFault> {
        if frame.0.first() != Some(&0xA5) {
            return Err(PackFrameFault::InvalidHeader);
        }
        let marker = frame.0.remove(0);
        assert_eq!(marker, 0xA5);
        self.0.decode_pack(frame, expected_build, expected_key)
    }
}

/// Give a second cache namespace to the same build and group.
struct AlternateKeys<K>(K);

impl<K: PackKey> PackKey for AlternateKeys<K> {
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

#[test]
fn selected_keys_control_both_the_written_pack_and_the_next_lookup() {
    let dir = tempdir().expect("tempdir");
    let directory = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from("alternate-build");
    let languages = [sample_language()];
    let groups = [LoadGroup {
        packs: &[],
        hosted: &[],
        languages: &languages,
    }];
    let canonical = PackKeyService::new(CatalogService, CatalogService, Off)
        .compute_group_key(V1, &build, &groups[0]);
    let marked = PackKeyService::new(CatalogService, CatalogService, Off).compute_group_key(
        PackVersion {
            frame: VersionLabel(*b"TEST1"),
            payload: VersionLabel(*b"TEST2"),
        },
        &build,
        &groups[0],
    );
    assert_ne!(marked, canonical);
    let alternate = PackGroupKey(marked.0.map(|byte| !byte));
    let restores = AtomicUsize::new(0);
    let recorder = Recorder::default();
    let loader = MockLoad::default();
    let snapshots = ryo_programs::ProgramSnapshotService::new(
        ryo_operators::factory::new(recorder.clone(), {
            use ryo_table::table::interface::TableServicePort as _;
            use ryo_tree::trees::interface::TreesServicePort as _;
            let tables = ryo_table::factory::new(
                instrumentation::Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            );
            ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                .lookup()
                .clone()
        })
        .snapshots(),
        ryo_symbols::factory::new(recorder.clone()),
        recorder.clone(),
    );
    let adapter = super::factory::new(
        loader.clone(),
        PackCacheState::resolve(
            PackCachePolicy::Enabled(PackCacheLocation {
                directory: directory.clone(),
                build: PackBuild::Explicit(build),
            }),
            AlternateKeys(PackKeyService::new(
                CatalogService,
                CatalogService,
                recorder.clone(),
            )),
            MarkedFrame(FrameCodecService::new(
                crate::outbound::load::adapters::programs::types::PostcardEnvelope,
                MarkedPayload(PackFormat::new(CatalogService, recorder.clone()).program_codec()),
                |snapshot| {
                    let _previous = restores.fetch_add(1, Ordering::SeqCst);
                    snapshots.restore_programs(snapshot)
                },
                recorder.clone(),
            )),
        ),
        recorder.clone(),
    );
    assert_eq!(adapter.load(LoadGroups { groups: &groups }).len(), 1);
    assert!(pack_file_path(&directory, alternate).is_file());
    assert!(
        read(pack_file_path(&directory, alternate))
            .expect("persisted group")
            .ends_with(b"alternate-payload")
    );
    assert_eq!(
        read(pack_file_path(&directory, alternate))
            .expect("persisted frame")
            .first(),
        Some(&0xA5)
    );
    assert!(!pack_file_path(&directory, canonical).exists());
    assert_eq!(adapter.load(LoadGroups { groups: &groups }).len(), 1);
    assert_eq!(loader.seen.lock().expect("seen loads").len(), 1);
    assert_eq!(key_calls(&recorder), Some(2));
    assert_eq!(restores.load(Ordering::SeqCst), 1);
}

/// Read the number of completed key lookups from the current worker's recorder.
fn key_calls(recorder: &Recorder) -> Option<u64> {
    let snapshot = recorder.snapshot().expect("balanced cache spans");
    let worker = snapshot
        .threads
        .get(&std::thread::current().id())
        .expect("recorded load");
    worker.points.get("ryo_query::outbound::load::adapters::programs::concepts::pack_key::service::compute_group_key")
        .map(|point| point.calls)
}

#[test]
fn unavailable_or_disabled_cache_loads_without_computing_a_key() {
    let dir = tempdir().expect("tempdir");
    let languages = [sample_language()];
    let groups = [LoadGroup {
        packs: &[],
        hosted: &[],
        languages: &languages,
    }];
    for policy in [
        PackCachePolicy::Disabled,
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: PackCacheDirectory::from(dir.path().to_path_buf()),
            build: PackBuild::Unavailable,
        }),
    ] {
        let recorder = Recorder::default();
        let loader = MockLoad::default();
        let adapter = programs_with_blake3_cache(
            loader.clone(),
            CatalogService,
            snapshots_for(recorder.clone()),
            policy,
            recorder.clone(),
        );
        assert_eq!(adapter.load(LoadGroups { groups: &groups }).len(), 1);
        assert_eq!(loader.seen.lock().expect("seen loads").len(), 1);
        assert_eq!(key_calls(&recorder), None);
        let snapshot = recorder.snapshot().expect("balanced load spans");
        let group: &str = PointName::from(LoadPoint::Group).into();
        let point = &snapshot.threads[&std::thread::current().id()].points[group];
        assert_eq!(point.calls, 1);
        assert!(
            point.outcomes.is_empty(),
            "no hit or miss without a usable cache"
        );
    }
    assert!(read_dir(dir.path()).expect("empty cache").next().is_none());
}

/// Put every relation beyond the canonical range, forcing two-byte wire ordinals.
#[derive(Clone, Copy)]
struct OffsetRelations<const BASE: usize>;

impl<const BASE: usize> PackRelations for OffsetRelations<BASE> {
    fn ordinal(&self, relation: Relation) -> Count {
        Count::from(usize::from(CatalogService.ordinal(relation)) + BASE)
    }
    fn relation_at(&self, ordinal: Count) -> Option<Relation> {
        CatalogService.relation_at(Count::from(usize::from(ordinal).checked_sub(BASE)?))
    }
}

#[test]
fn numbering_and_each_codec_version_partition_even_an_empty_group() {
    let group = LoadGroup {
        packs: &[],
        hosted: &[],
        languages: &[],
    };
    let build = PackBuildIdentity::from("test");
    let keys = PackKeyService::new(CatalogService, CatalogService, Off);
    let canonical = keys.compute_group_key(V1, &build, &group);
    let other = PackKeyService::new(OffsetRelations::<32768>, CatalogService, Off);
    assert_ne!(canonical, other.compute_group_key(V1, &build, &group));
    for version in [
        PackVersion {
            frame: VersionLabel(*b"TEST1"),
            ..V1
        },
        PackVersion {
            payload: VersionLabel(*b"TEST2"),
            ..V1
        },
    ] {
        assert_ne!(canonical, keys.compute_group_key(version, &build, &group));
    }
}

/// The tree and child relations collide at the child's valid ordinal.
#[derive(Clone, Copy)]
struct CollidingRelations;
impl PackRelations for CollidingRelations {
    fn ordinal(&self, relation: Relation) -> Count {
        if relation == Relation::SyntaxTree {
            CatalogService.ordinal(Relation::SyntaxChild)
        } else {
            CatalogService.ordinal(relation)
        }
    }
    fn relation_at(&self, ordinal: Count) -> Option<Relation> {
        CatalogService.relation_at(ordinal)
    }
}

#[test]
fn colliding_ordinals_cannot_alias_distinct_language_supplies() {
    let keys = PackKeyService::new(CollidingRelations, CatalogService, Off);
    let build = PackBuildIdentity::from(String::from("build-v1"));
    let key = |relation| {
        let mut language = sample_language();
        language.supplies[0].relation = relation;
        keys.compute_group_key(
            V1,
            &build,
            &LoadGroup {
                packs: &[],
                hosted: &[],
                languages: &[language],
            },
        )
    };
    assert_ne!(key(Relation::SyntaxTree), key(Relation::SyntaxChild));
}

/// An invalid ordinal must fail every active encoder without discarding the compilation.
fn check_ordinal_failure<C>(catalog: C, group: LoadGroup<'_>, build: &PackBuildIdentity)
where
    C: PackRelations + Copy + Send + Sync,
{
    let dir = tempdir().expect("invalid ordinal cache");
    let (loader, calls) = counting_real_load(ryo_symbols::factory::new(Off));
    let recorder = Recorder::default();
    let cache = PackFormat::new(catalog, recorder.clone()).cache(
        snapshots_for(recorder.clone()),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: PackCacheDirectory::from(dir.path().to_path_buf()),
            build: PackBuild::Explicit(build.clone()),
        }),
    );
    let adapter = super::factory::new(loader, cache, recorder.clone());
    let result = adapter.load(LoadGroups { groups: &[group] });
    assert!(result[0].refused.is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(read_dir(dir.path()).expect("cache").next().is_none());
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
    let invalid = PackFormat::new(catalog, Off).program_codec();
    assert_eq!(
        invalid.encode_programs_payload(&result[0].programs),
        Err(PackFrameFault::InvalidOrdinal)
    );
}

/// A real compilation using the selected numbering must survive a cache hit.
/// Reading its payload with the ordinary catalog must instead reject its ordinals.
fn check_catalog_wiring(group: LoadGroup<'_>, build: &PackBuildIdentity) {
    let dir = tempdir().expect("catalog directory");
    let directory = PackCacheDirectory::from(dir.path().to_path_buf());
    let (loader, calls) = counting_real_load(ryo_symbols::factory::new(Off));
    let cache = PackFormat::new(OffsetRelations::<32768>, Off).cache(
        snapshots_for(Off),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: directory.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
    );
    let adapter = super::factory::new(loader, cache, Off);
    let key = PackKeyService::new(OffsetRelations::<32768>, CatalogService, Off)
        .compute_group_key(V1, build, &group);
    let canonical = PackKeyService::new(CatalogService, CatalogService, Off)
        .compute_group_key(V1, build, &group);
    assert_ne!(key, canonical);
    let first = adapter.load(LoadGroups { groups: &[group] });
    let bytes = read(pack_file_path(&directory, key)).expect("key uses selected catalog");
    assert!(!pack_file_path(&directory, canonical).exists());
    let ordinary = FrameCodecService::new(
        crate::outbound::load::adapters::programs::types::PostcardEnvelope,
        PackFormat::new(CatalogService, Off).program_codec(),
        {
            let snapshots = ryo_programs::ProgramSnapshotService::new(
                ryo_operators::factory::new(Off, {
                    use ryo_table::table::interface::TableServicePort as _;
                    use ryo_tree::trees::interface::TreesServicePort as _;
                    let tables = ryo_table::factory::new(
                        instrumentation::Off,
                        ryo_table::row_lookup::types::IndexSpare::default(),
                    );
                    ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                        .lookup()
                        .clone()
                })
                .snapshots(),
                ryo_symbols::factory::new(Off),
                Off,
            );
            move |snapshot| snapshots.restore_programs(snapshot)
        },
        Off,
    );
    assert!(matches!(
        ordinary.decode_pack(EncodedPack(bytes), build, key),
        Err(PackFrameFault::InvalidDomain)
    ));
    let second = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let ordinal = RuleOrdinal::from(0_u32);
    assert_eq!(
        bases(&first[0].programs, ordinal),
        bases(&second[0].programs, ordinal)
    );
}

/// Observe substitutions independently of the production recorder.
#[derive(Clone)]
struct ConversionProbe<T> {
    /// Real conversion behind the selected probe.
    inner: T,
    /// Snapshot requests made by the cache.
    writes: Arc<AtomicUsize>,
    /// Restore requests made by the cache.
    reads: Arc<AtomicUsize>,
}
impl<T> ConversionProbe<T> {
    fn new(inner: T) -> Self {
        Self {
            inner,
            writes: Arc::default(),
            reads: Arc::default(),
        }
    }
    fn check(&self) {
        assert_eq!(self.writes.load(Ordering::SeqCst), 1);
        assert_eq!(self.reads.load(Ordering::SeqCst), 1);
    }
}
impl<T: ryo_operators::SnapshotServicePort> ryo_operators::SnapshotServicePort
    for ConversionProbe<T>
{
    fn snapshot_prepared(
        &self,
        program: &ryo_operators::PreparedProgram,
    ) -> ryo_operators::PreparedSnapshot {
        let _previous = self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.snapshot_prepared(program)
    }
    fn restore_prepared(
        &self,
        snapshot: ryo_operators::PreparedSnapshot,
    ) -> Result<ryo_operators::PreparedProgram, ryo_operators::PreparedRestoreFault> {
        let _previous = self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.restore_prepared(snapshot)
    }
}
impl<T: ryo_programs::ProgramSnapshots> ryo_programs::ProgramSnapshots for ConversionProbe<T> {
    type Instruments = T::Instruments;
    fn snapshot_programs(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<ryo_programs::ProgramsSnapshot, ryo_programs::ProgramsSnapshotFault> {
        let _previous = self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.snapshot_programs(programs)
    }
    fn restore_programs(
        &self,
        snapshot: ryo_programs::ProgramsSnapshot,
    ) -> Result<ryo_programs::Programs, ryo_programs::ProgramsRestoreFault> {
        let _previous = self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.restore_programs(snapshot)
    }
}

/// The first cache miss extracts one plan and subsequent hits only restore its bytes.
fn assert_single_snapshot(recorder: &Recorder, lookups: u64) {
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
        calls("ryo_operators::prepare::concepts::snapshot::service::snapshot_prepared"),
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
        "ryo_operators::prepare::concepts::snapshot::service::restore_prepared",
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
fn check_read_outcomes(recorder: &Recorder) {
    let recording = recorder.snapshot().expect("all frame reads finished");
    let points = &recording.threads[&std::thread::current().id()].points;
    let point = &points["ryo_query::outbound::load::adapters::programs::concepts::frame_codec::service::decode_pack"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 1);
}

/// Compare the canonical address and bytes against the historical capture.
fn check_captured_frame(cache_dir: &PackCacheDirectory, pack_path: &std::path::Path) -> Vec<u8> {
    let expected =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/load/persisted");
    let address = std::fs::read_to_string(expected.join("key.txt")).expect("reference address");
    assert_eq!(
        pack_path,
        packs_dir(cache_dir).join(format!("{}.ryopack", address.trim_end()))
    );
    let frame = read(expected.join("frame.capture")).expect("reference frame");
    assert_eq!(read(pack_path).expect("persisted pack"), frame);

    frame
}

/// Compare the executable rule projection recovered from the selected plan.
fn check_rule_projection(first: &LoadedRules, second: &LoadedRules) {
    let ord = RuleOrdinal::from(0_u32);
    assert_eq!(
        admission(&second.programs, ord),
        admission(&first.programs, ord)
    );
    assert_eq!(bases(&second.programs, ord), bases(&first.programs, ord));
    assert_eq!(
        program_emit(&second.programs, ord),
        program_emit(&first.programs, ord)
    );
}
#[test]
fn miss_writes_pack_and_hit_restores_without_recompiling() {
    let dir = tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from(String::from("build-v1"));
    let (loader, calls) = counting_real_load(ryo_symbols::factory::new(Off));
    let recorder = Recorder::default();
    let plans = ConversionProbe::new(
        ryo_operators::factory::new(recorder.clone(), {
            use ryo_table::table::interface::TableServicePort as _;
            use ryo_tree::trees::interface::TreesServicePort as _;
            let tables = ryo_table::factory::new(
                instrumentation::Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            );
            ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                .lookup()
                .clone()
        })
        .snapshots(),
    );
    let programs = ConversionProbe::new(ryo_programs::ProgramSnapshotService::new(
        plans.clone(),
        ryo_symbols::factory::new(recorder.clone()),
        recorder.clone(),
    ));
    let adapter = programs_with_blake3_cache(
        loader,
        CatalogService,
        programs.clone(),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        recorder.clone(),
    );

    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
    let rule_id = RuleId::try_from(WrittenText::from(String::from("rule_a"))).expect("rule id");
    let rule_text = RuleText::Written(QueryText::from(String::from(
        "let items = select id, kind, text, file, span from \"syntax-tree\" where kind = \"entry\";\nemit items subject \"file\" key(\"span\");",
    )));
    let rules = single_kind_rule(&rule_id, &rule_text);
    let packs = [LoadPack {
        modules: &catalog,
        rules: &rules,
    }];
    let languages = [sample_language()];
    let group = LoadGroup {
        packs: &packs,
        hosted: &[],
        languages: &languages,
    };

    check_catalog_wiring(group, &build);
    check_ordinal_failure(OffsetRelations::<65536>, group, &build);
    check_ordinal_failure(CollidingRelations, group, &build);
    let first = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 1_usize);
    assert_eq!(group_outcome_count(&recorder, LoadOutcome::Miss), 1_u64);
    assert_eq!(group_outcome_count(&recorder, LoadOutcome::Hit), 0_u64);
    assert_single_snapshot(&recorder, 1);

    let key = PackKeyService::new(CatalogService, CatalogService, Off)
        .compute_group_key(V1, &build, &group);
    let pack_path = pack_file_path(&cache_dir, key);
    let frame = check_captured_frame(&cache_dir, &pack_path);
    let second = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 1_usize);
    assert_eq!(group_outcome_count(&recorder, LoadOutcome::Hit), 1_u64);
    assert_single_snapshot(&recorder, 2);
    programs.check();
    plans.check();

    check_rule_projection(&first[0], &second[0]);

    // Corrupting the on-disk pack fails closed, recompiles, and atomically overwrites.
    write(&pack_path, b"corrupted bytes").expect("corrupt pack file");
    let third = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 2_usize);
    assert!(third[0].refused.is_empty());
    check_read_outcomes(&recorder);

    assert_eq!(read(&pack_path).expect("repaired pack"), frame);
    // Subsequent load hits the freshly overwritten pack.
    let _fourth = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 2_usize);

    // Changing rule text changes group_key and causes a cache miss.
    let changed_text = RuleText::Written(QueryText::from(String::from(
        "let items = select id, kind, text, file, span from \"syntax-tree\" where kind = \"comment\";\nemit items subject \"file\" key(\"span\");",
    )));
    let changed_rules = single_kind_rule(&rule_id, &changed_text);
    let changed_packs = [LoadPack {
        modules: &catalog,
        rules: &changed_rules,
    }];
    let changed_group = LoadGroup {
        packs: &changed_packs,
        hosted: &[],
        languages: &languages,
    };
    let _fifth = adapter.load(LoadGroups {
        groups: &[changed_group],
    });
    assert_eq!(calls.load(Ordering::SeqCst), 3_usize);

    // Different build identity misses even in the same cache directory.
    let (other_loader, other_calls) = counting_real_load(ryo_symbols::factory::new(Off));
    let other_adapter = programs_with_blake3_cache(
        other_loader,
        CatalogService,
        snapshots_for(NoopInstruments),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir,
            build: PackBuild::Explicit(PackBuildIdentity::from(String::from("build-v2"))),
        }),
        NoopInstruments,
    );
    let _sixth = other_adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(other_calls.load(Ordering::SeqCst), 1_usize);
}

#[test]
fn refused_rules_are_never_cached() {
    let dir = tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from(String::from("build-v1"));
    let (loader, calls) = counting_real_load(ryo_symbols::factory::new(Off));
    let adapter = programs_with_blake3_cache(
        loader,
        CatalogService,
        snapshots_for(NoopInstruments),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        NoopInstruments,
    );

    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
    let bad_id = RuleId::try_from(WrittenText::from(String::from("bad_rule"))).expect("rule id");
    let bad_text = RuleText::Missing;
    let bad_rules = [LoadRule {
        rule: &bad_id,
        role: RuleRole::Emits,
        text: &bad_text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let bad_packs = [LoadPack {
        modules: &catalog,
        rules: &bad_rules,
    }];
    let languages = [sample_language()];
    let bad_group = LoadGroup {
        packs: &bad_packs,
        hosted: &[],
        languages: &languages,
    };

    let res = adapter.load(LoadGroups {
        groups: &[bad_group],
    });
    assert!(
        !res[0].refused.is_empty(),
        "missing rule text must be refused"
    );
    let codec = PackFormat::new(CatalogService, Off).program_codec();
    assert_eq!(
        codec.encode_programs_payload(&res[0].programs),
        Err(PackFrameFault::SnapshotRefused)
    );
    assert!(
        !pack_file_path(
            &cache_dir,
            PackKeyService::new(CatalogService, CatalogService, Off)
                .compute_group_key(V1, &build, &bad_group)
        )
        .exists(),
        "refused group must never be written to disk"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1_usize);
}

#[test]
fn eviction_caps_packs_dir() {
    let dir = tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from(String::from("build-v1"));
    let (loader, _calls) = counting_real_load(ryo_symbols::factory::new(Off));
    let adapter = programs_with_blake3_cache(
        loader,
        CatalogService,
        snapshots_for(NoopInstruments),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        NoopInstruments,
    );
    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
    let languages = [sample_language()];

    // Write MAX_CACHED_PACKS + 3 distinct valid groups with explicit ascending mtimes; verify cap.
    let mut base_time = None;
    let total = MAX_CACHED_PACKS + 3_usize;
    let mut keys = Vec::with_capacity(total);
    for idx in 0..total {
        let id = RuleId::try_from(WrittenText::from(format!("rule_{idx}"))).expect("rule id");
        let text = RuleText::Written(QueryText::from(String::from(
            "let items = select id, kind, text, file, span from \"syntax-tree\" where kind = \"entry\";\nemit items subject \"file\" key(\"span\");",
        )));
        let rules = [LoadRule {
            rule: &id,
            role: RuleRole::Emits,
            text: &text,
            parameters: &[],
            observes: &[],
            ordinal: RuleOrdinal::from(0_u32),
            tables: &[],
        }];
        let packs = [LoadPack {
            modules: &catalog,
            rules: &rules,
        }];
        let group = LoadGroup {
            packs: &packs,
            hosted: &[],
            languages: &languages,
        };
        let key = PackKeyService::new(CatalogService, CatalogService, Off)
            .compute_group_key(V1, &build, &group);
        let _loaded = adapter.load(LoadGroups { groups: &[group] });
        let path = pack_file_path(&cache_dir, key);
        let anchor = *base_time.get_or_insert_with(|| {
            metadata(&path)
                .expect("pack metadata")
                .modified()
                .expect("pack mtime")
        });
        if let Ok(file) = OpenOptions::new().write(true).open(&path) {
            let offset = u64::try_from(idx).unwrap_or(0_u64).saturating_mul(10_u64);
            drop(file.set_modified(anchor + Duration::from_secs(offset)));
        }
        keys.push(key);
    }

    let kept_count = read_dir(packs_dir(&cache_dir))
        .expect("packs dir exists")
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.ends_with(PACK_FILE_EXTENSION))
        })
        .count();
    assert_eq!(kept_count, MAX_CACHED_PACKS);
    assert!(
        !pack_file_path(&cache_dir, keys[0]).exists(),
        "oldest pack should be evicted"
    );
    assert!(
        pack_file_path(&cache_dir, keys[total - 1]).exists(),
        "newest pack should be retained"
    );
}

#[test]
fn rechecksummed_payload_truncations_and_mutations_never_panic() {
    let dir = tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from(String::from("build-fuzz"));
    let (loader, calls) = counting_real_load(ryo_symbols::factory::new(Off));
    let adapter = programs_with_blake3_cache(
        loader,
        CatalogService,
        snapshots_for(NoopInstruments),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        NoopInstruments,
    );
    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
    let rule_id = RuleId::try_from(WrittenText::from(String::from("fuzz_r0"))).expect("rule id");
    let text = RuleText::Written(QueryText::from(String::from(
        "let items = select id, kind, text, file, span from \"syntax-tree\" where kind = \"entry\";\nemit items subject \"file\" key(\"span\");",
    )));
    let rules = single_kind_rule(&rule_id, &text);
    let packs = [LoadPack {
        modules: &catalog,
        rules: &rules,
    }];
    let languages = [sample_language()];
    let group = LoadGroup {
        packs: &packs,
        hosted: &[],
        languages: &languages,
    };
    let key = PackKeyService::new(CatalogService, CatalogService, Off)
        .compute_group_key(V1, &build, &group);
    let path = pack_file_path(&cache_dir, key);

    let initial = adapter.load(LoadGroups { groups: &[group] });
    assert!(initial[0].refused.is_empty());
    let valid_bytes = read(&path).expect("initial pack written");
    let body = &valid_bytes[PACK_CHECKSUM_BYTES..];

    let reframe = |mutated_body: &[u8]| -> Vec<u8> {
        let mut frame = blake3::hash(mutated_body).as_bytes().to_vec();
        frame.extend_from_slice(mutated_body);
        frame
    };

    // Every strict prefix of the body with a valid checksum must fail closed and trigger a miss.
    let step = (body.len() / 24_usize).max(1_usize);
    let mut expected_calls = calls.load(Ordering::SeqCst);
    for len in (0..body.len()).step_by(step) {
        write(&path, reframe(&body[..len])).expect("write truncated pack");
        let reloaded = adapter.load(LoadGroups { groups: &[group] });
        expected_calls += 1_usize;
        assert_eq!(calls.load(Ordering::SeqCst), expected_calls);
        assert!(reloaded[0].refused.is_empty());
    }

    // Sweeping byte-flips across payload offsets with valid checksums must never panic.
    let before_flips = calls.load(Ordering::SeqCst);
    for offset in (0..body.len()).step_by(step) {
        let mut flipped = body.to_vec();
        flipped[offset] ^= 0xFF_u8;
        write(&path, reframe(&flipped)).expect("write mutated pack");
        let reloaded = adapter.load(LoadGroups { groups: &[group] });
        assert!(reloaded[0].refused.is_empty());
    }
    assert!(
        calls.load(Ordering::SeqCst) > before_flips,
        "mutated payload offsets should trigger fail-closed recompilation"
    );
}

/// Select a matched reader and writer for this test cache.
fn snapshots_for<I>(
    kit: I,
) -> impl ryo_programs::ProgramSnapshots<Instruments = I> + Send + Sync + Clone
where
    I: instrumentation::Instruments,
{
    ryo_programs::ProgramSnapshotService::new(
        ryo_operators::factory::new(kit.clone(), {
            use ryo_table::table::interface::TableServicePort as _;
            use ryo_tree::trees::interface::TreesServicePort as _;
            let tables = ryo_table::factory::new(
                instrumentation::Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            );
            ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                .lookup()
                .clone()
        })
        .snapshots(),
        ryo_symbols::factory::new(kit.clone()),
        kit,
    )
}

#[test]
fn program_codec_rejects_trailing_bytes_after_the_shared_plan_tag() {
    let codec = PackFormat::new(CatalogService, Off).program_codec();
    let mut payload = vec![
        1, b'x', 1, 1, 0, 0, // symbol bytes, end offsets, reserved IDs and absent ID
        0, 0, // plans and catalogs
        0, 0, 0, 0, // admitted rules and emits, each preceded by its index
        0, 0, 0, 0, // coverage indexes, coverages and plan index
        0, // no shared plan
    ];
    let decoded = codec
        .decode_programs_payload(WireBytes(&payload))
        .expect("complete payload");
    assert_eq!(decoded.symbols.bytes.0, b"x");
    payload.push(0);
    assert!(matches!(
        codec.decode_programs_payload(WireBytes(&payload)),
        Err(PackDecodeFault::InvalidPayload)
    ));
}
