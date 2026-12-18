//! Contract, group-order forwarding, on-disk `.ryopack` cache, and instrumentation proofs for
//! `LoadProgramsAdapter`.

use super::concepts::frame_codec::factory as frame_codec_factory;
use super::concepts::frame_codec::interface::FrameCodecServicePort as _;
use super::concepts::pack_key::factory as pack_key_factory;
use super::concepts::pack_key::interface::PackKeyServicePort as _;
use super::concepts::pack_wire::types::WireBytes;
use super::concepts::program_codec::interface::ProgramCodecServicePort as _;
use super::constants::{MAX_CACHED_PACKS, PACK_CHECKSUM_BYTES, PACK_FILE_EXTENSION};
use super::fixtures::{
    self, AlternateKeys, CollidingRelations, ConversionProbe, MarkedFrame, MarkedPayload, MockLoad,
    OffsetRelations, SeenGroup, V1,
};
use super::types::{PackDecodeFault, PackVersion, VersionLabel};
use super::writer;
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::load::fixtures::{fake, queries};
use crate::outbound::load::interface::LoadOutboundPort as _;
use crate::outbound::load::types::{
    LoadGroup, LoadGroups, LoadOutcome, LoadPack, LoadPoint, LoadRule, PackBuild,
    PackBuildIdentity, PackCacheDirectory, PackCacheLocation, PackCachePolicy, PackFrameFault,
    PackGroupKey,
};
use instrumentation::recording::Recorder;
use instrumentation::{Off, PointName};
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_programs::load::interface::LoadServicePort as _;
use ryo_programs::load::types::{ProgramBasesView, ProgramCutView, ProgramEmitView};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::HostKind;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::{QueryText, QueryView};
use ryo_ryoql::ryo_ql_syntax::schema::{QueryModuleCatalog, RyoQlQuery};
use std::fs;
use std::fs::OpenOptions;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

#[test]
fn passes_contract() {
    let adapter = fixtures::uncached_adapter(MockLoad::default(), NoopInstruments);
    crate::outbound::load::fixtures::contract::check(&adapter);

    let dir = tempfile::tempdir().expect("tempdir");
    let cached = fixtures::cached_adapter(
        MockLoad::default(),
        fake::shared_catalog(Off),
        fake::snapshots_for(NoopInstruments),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: PackCacheDirectory::from(dir.path().to_path_buf()),
            build: PackBuild::Explicit(PackBuildIdentity::from(String::from("test-build"))),
        }),
        NoopInstruments,
    );
    crate::outbound::load::fixtures::contract::check(&cached);
}

#[test]
fn forwards_groups_in_order_and_records_points() {
    let mock = MockLoad::default();
    let recorder = Recorder::default();
    let metered = fixtures::uncached_adapter(mock.clone(), recorder.clone());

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
    let catalog = <&QueryModuleCatalog>::from(&dummy_query);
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
    let host_a = [fixtures::hosted_relation("host_a", HostKind::Text)];
    let host_b = [fixtures::hosted_relation("host_b", HostKind::Number)];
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

#[test]
fn project_and_file_inputs_have_distinct_programs() {
    let (loader, _) = fixtures::counting_real_load();
    let adapter = fixtures::uncached_adapter(loader, NoopInstruments);
    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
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
        let rules = fixtures::single_kind_rule(&id, &text);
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
            matches!(ProgramBasesView::from((&item.programs, ordinal)).0, Ok([base]) if base.name.as_ref() == relation),
            "{descriptor}"
        );
        assert_eq!(
            ProgramEmitView::from((&item.programs, ordinal))
                .0
                .expect("admitted emit")
                .subject
                .as_ref(),
            subject
        );
        assert!(matches!(
            (
                descriptor,
                ProgramCutView::from((&item.programs, ordinal)).0
            ),
            (
                "cross_file",
                Ok(ryo_plan::partition::types::RuleCut::ProjectOnly)
            ) | (
                "filesystem.line-count",
                Ok(ryo_plan::partition::types::RuleCut::FileLocal)
            )
        ));
    }
}

#[test]
fn selected_keys_control_both_the_written_pack_and_the_next_lookup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let directory = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from("alternate-build");
    let languages = [fixtures::sample_language()];
    let groups = [LoadGroup {
        packs: &[],
        hosted: &[],
        languages: &languages,
    }];
    let canonical =
        pack_key_factory::new(fake::shared_catalog(Off), fake::shared_catalog(Off), Off)
            .compute_group_key(V1, &build, &groups[0]);
    let marked = pack_key_factory::new(fake::shared_catalog(Off), fake::shared_catalog(Off), Off)
        .compute_group_key(
            PackVersion {
                frame: VersionLabel(*b"TEST1"),
                payload: VersionLabel(*b"TEST2"),
            },
            &build,
            &groups[0],
        );
    assert_ne!(marked, canonical);
    let alternate = PackGroupKey(marked.0.map(|byte| !byte));
    let restores = Arc::new(AtomicUsize::new(0));
    let recorder = Recorder::default();
    let loader = MockLoad::default();
    let snapshots = fake::snapshots_for(recorder.clone());
    let keys = AlternateKeys(pack_key_factory::new(
        fake::shared_catalog(Off),
        fake::shared_catalog(Off),
        recorder.clone(),
    ));
    let payload = MarkedPayload(fixtures::program_codec(
        fake::shared_catalog(Off),
        snapshots.clone(),
        recorder.clone(),
    ));
    let restores_in_codec = Arc::clone(&restores);
    let frame = Arc::new(MarkedFrame(frame_codec_factory::new(
        payload,
        move |snapshot| {
            let _previous = restores_in_codec.fetch_add(1, Ordering::SeqCst);
            snapshots.restore_programs(snapshot)
        },
        recorder.clone(),
    )));
    let frame_decode = Arc::clone(&frame);
    let version = fixtures::frame_version(&*frame);
    let loader_in_adapter = loader.clone();
    let adapter = super::factory::new(
        move |request| loader_in_adapter.load(request),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: directory.clone(),
            build: PackBuild::Explicit(build),
        }),
        move |b, g| keys.compute_group_key(version, b, g),
        move |b, k, p| frame.encode_pack(b, k, p),
        move |raw, b, k| frame_decode.decode_pack(raw, b, k),
        recorder.clone(),
    );
    assert_eq!(adapter.load(LoadGroups { groups: &groups }).len(), 1);
    assert!(writer::pack_file_path(&directory, alternate).is_file());
    assert!(
        fs::read(writer::pack_file_path(&directory, alternate))
            .expect("persisted group")
            .ends_with(b"alternate-payload")
    );
    assert_eq!(
        fs::read(writer::pack_file_path(&directory, alternate))
            .expect("persisted frame")
            .first(),
        Some(&0xA5)
    );
    assert!(!writer::pack_file_path(&directory, canonical).exists());
    assert_eq!(adapter.load(LoadGroups { groups: &groups }).len(), 1);
    assert_eq!(loader.seen.lock().expect("seen loads").len(), 1);
    assert_eq!(fixtures::key_calls(&recorder), Some(2));
    assert_eq!(restores.load(Ordering::SeqCst), 1);
}

#[test]
fn unavailable_or_disabled_cache_loads_without_computing_a_key() {
    let dir = tempfile::tempdir().expect("tempdir");
    let languages = [fixtures::sample_language()];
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
        let adapter = fixtures::cached_adapter(
            loader.clone(),
            fake::shared_catalog(Off),
            fake::snapshots_for(recorder.clone()),
            policy,
            recorder.clone(),
        );
        assert_eq!(adapter.load(LoadGroups { groups: &groups }).len(), 1);
        assert_eq!(loader.seen.lock().expect("seen loads").len(), 1);
        assert_eq!(fixtures::key_calls(&recorder), None);
        let snapshot = recorder.snapshot().expect("balanced load spans");
        let group: &str = PointName::from(LoadPoint::Group).into();
        let point = &snapshot.threads[&std::thread::current().id()].points[group];
        assert_eq!(point.calls, 1);
        assert!(
            point.outcomes.is_empty(),
            "no hit or miss without a usable cache"
        );
    }
    assert!(
        fs::read_dir(dir.path())
            .expect("empty cache")
            .next()
            .is_none()
    );
}

#[test]
fn numbering_and_each_codec_version_partition_even_an_empty_group() {
    let group = LoadGroup {
        packs: &[],
        hosted: &[],
        languages: &[],
    };
    let build = PackBuildIdentity::from("test");
    let keys = pack_key_factory::new(fake::shared_catalog(Off), fake::shared_catalog(Off), Off);
    let canonical = keys.compute_group_key(V1, &build, &group);
    let other = pack_key_factory::new(OffsetRelations::<32768>, fake::shared_catalog(Off), Off);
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

#[test]
fn colliding_ordinals_cannot_alias_distinct_language_supplies() {
    let keys = pack_key_factory::new(CollidingRelations, fake::shared_catalog(Off), Off);
    let build = PackBuildIdentity::from(String::from("build-v1"));
    let key = |relation| {
        let mut language = fixtures::sample_language();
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

#[test]
fn miss_writes_pack_and_hit_restores_without_recompiling() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from(String::from("build-v1"));
    let (loader, calls) = fixtures::counting_real_load();
    let recorder = Recorder::default();
    let plans = ConversionProbe::new(fake::plan_snapshots(recorder.clone()));
    let programs = ConversionProbe::new(ryo_programs::program_snapshot::factory::new(
        plans.clone(),
        fake::dictionaries(recorder.clone()),
        recorder.clone(),
    ));
    let adapter = fixtures::cached_adapter(
        loader,
        fake::shared_catalog(Off),
        programs.clone(),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        recorder.clone(),
    );

    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
    let rule_id = RuleId::try_from(WrittenText::from(String::from("rule_a"))).expect("rule id");
    let rule_text = RuleText::Written(QueryText::from(String::from(
        "let items = select id, kind, text, file, span from \"syntax-tree\" where kind = \"entry\";\nemit items subject \"file\" key(\"span\");",
    )));
    let rules = fixtures::single_kind_rule(&rule_id, &rule_text);
    let packs = [LoadPack {
        modules: &catalog,
        rules: &rules,
    }];
    let languages = [fixtures::sample_language()];
    let group = LoadGroup {
        packs: &packs,
        hosted: &[],
        languages: &languages,
    };

    fixtures::check_catalog_wiring(group, &build);
    fixtures::check_ordinal_failure(OffsetRelations::<65536>, group, &build);
    fixtures::check_ordinal_failure(CollidingRelations, group, &build);
    let first = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 1_usize);
    assert_eq!(
        fixtures::group_outcome_count(&recorder, LoadOutcome::Miss),
        1_u64
    );
    assert_eq!(
        fixtures::group_outcome_count(&recorder, LoadOutcome::Hit),
        0_u64
    );
    fixtures::assert_single_snapshot(&recorder, 1);

    let key = pack_key_factory::new(fake::shared_catalog(Off), fake::shared_catalog(Off), Off)
        .compute_group_key(V1, &build, &group);
    let pack_path = writer::pack_file_path(&cache_dir, key);
    let frame = fixtures::check_captured_frame(&cache_dir, &pack_path);
    let second = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 1_usize);
    assert_eq!(
        fixtures::group_outcome_count(&recorder, LoadOutcome::Hit),
        1_u64
    );
    fixtures::assert_single_snapshot(&recorder, 2);
    programs.check();
    plans.check();

    fixtures::check_rule_projection(&first[0], &second[0]);

    // Corrupting the on-disk pack fails closed, recompiles, and atomically overwrites.
    fs::write(&pack_path, b"corrupted bytes").expect("corrupt pack file");
    let third = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 2_usize);
    assert!(third[0].refused.is_empty());
    fixtures::check_read_outcomes(&recorder);

    assert_eq!(fs::read(&pack_path).expect("repaired pack"), frame);
    // Subsequent load hits the freshly overwritten pack.
    let _fourth = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 2_usize);

    // Changing rule text changes group_key and causes a cache miss.
    let changed_text = RuleText::Written(QueryText::from(String::from(
        "let items = select id, kind, text, file, span from \"syntax-tree\" where kind = \"comment\";\nemit items subject \"file\" key(\"span\");",
    )));
    let changed_rules = fixtures::single_kind_rule(&rule_id, &changed_text);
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
    let (other_loader, other_calls) = fixtures::counting_real_load();
    let other_adapter = fixtures::cached_adapter(
        other_loader,
        fake::shared_catalog(Off),
        fake::snapshots_for(NoopInstruments),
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
    let dir = tempfile::tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from(String::from("build-v1"));
    let (loader, calls) = fixtures::counting_real_load();
    let adapter = fixtures::cached_adapter(
        loader,
        fake::shared_catalog(Off),
        fake::snapshots_for(NoopInstruments),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        NoopInstruments,
    );

    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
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
    let languages = [fixtures::sample_language()];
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
    let codec = fixtures::program_codec(fake::shared_catalog(Off), fake::snapshots_for(Off), Off);
    assert_eq!(
        codec.encode_programs_payload(&res[0].programs),
        Err(PackFrameFault::SnapshotRefused)
    );
    assert!(
        !writer::pack_file_path(
            &cache_dir,
            pack_key_factory::new(fake::shared_catalog(Off), fake::shared_catalog(Off), Off)
                .compute_group_key(V1, &build, &bad_group)
        )
        .exists(),
        "refused group must never be written to disk"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1_usize);
}

#[test]
fn eviction_caps_packs_dir() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from(String::from("build-v1"));
    let (loader, _calls) = fixtures::counting_real_load();
    let adapter = fixtures::cached_adapter(
        loader,
        fake::shared_catalog(Off),
        fake::snapshots_for(NoopInstruments),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        NoopInstruments,
    );
    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
    let languages = [fixtures::sample_language()];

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
        let key = pack_key_factory::new(fake::shared_catalog(Off), fake::shared_catalog(Off), Off)
            .compute_group_key(V1, &build, &group);
        let _loaded = adapter.load(LoadGroups { groups: &[group] });
        let path = writer::pack_file_path(&cache_dir, key);
        let anchor = *base_time.get_or_insert_with(|| {
            fs::metadata(&path)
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

    let kept_count = fs::read_dir(writer::packs_dir(&cache_dir))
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
        !writer::pack_file_path(&cache_dir, keys[0]).exists(),
        "oldest pack should be evicted"
    );
    assert!(
        writer::pack_file_path(&cache_dir, keys[total - 1]).exists(),
        "newest pack should be retained"
    );
}

#[test]
fn rechecksummed_payload_truncations_and_mutations_never_panic() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = PackBuildIdentity::from(String::from("build-fuzz"));
    let (loader, calls) = fixtures::counting_real_load();
    let adapter = fixtures::cached_adapter(
        loader,
        fake::shared_catalog(Off),
        fake::snapshots_for(NoopInstruments),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        NoopInstruments,
    );
    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
    let rule_id = RuleId::try_from(WrittenText::from(String::from("fuzz_r0"))).expect("rule id");
    let text = RuleText::Written(QueryText::from(String::from(
        "let items = select id, kind, text, file, span from \"syntax-tree\" where kind = \"entry\";\nemit items subject \"file\" key(\"span\");",
    )));
    let rules = fixtures::single_kind_rule(&rule_id, &text);
    let packs = [LoadPack {
        modules: &catalog,
        rules: &rules,
    }];
    let languages = [fixtures::sample_language()];
    let group = LoadGroup {
        packs: &packs,
        hosted: &[],
        languages: &languages,
    };
    let key = pack_key_factory::new(fake::shared_catalog(Off), fake::shared_catalog(Off), Off)
        .compute_group_key(V1, &build, &group);
    let path = writer::pack_file_path(&cache_dir, key);

    let initial = adapter.load(LoadGroups { groups: &[group] });
    assert!(initial[0].refused.is_empty());
    let valid_bytes = fs::read(&path).expect("initial pack written");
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
        fs::write(&path, reframe(&body[..len])).expect("write truncated pack");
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
        fs::write(&path, reframe(&flipped)).expect("write mutated pack");
        let reloaded = adapter.load(LoadGroups { groups: &[group] });
        assert!(reloaded[0].refused.is_empty());
    }
    assert!(
        calls.load(Ordering::SeqCst) > before_flips,
        "mutated payload offsets should trigger fail-closed recompilation"
    );
}

#[test]
fn program_codec_rejects_trailing_bytes_after_the_shared_plan_tag() {
    let codec = fixtures::program_codec(fake::shared_catalog(Off), fake::snapshots_for(Off), Off);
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
