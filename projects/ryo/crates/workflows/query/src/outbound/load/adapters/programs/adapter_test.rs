//! Contract, group-order forwarding, on-disk `.ryopack` cache, and instrumentation proofs for
//! `LoadProgramsAdapter`.

use super::constants::{MAX_CACHED_PACKS, PACK_FILE_EXTENSION};
use super::fixtures::{self, MockLoad, SeenGroup};
use super::writer;
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::load::fixtures::queries;
use crate::outbound::load::interface::LoadOutboundPort as _;
use crate::outbound::load::types::{
    LoadBuildIdentity, LoadGroup, LoadGroups, LoadOutcome, LoadPack, LoadPoint, LoadRule,
    PackBuild, PackCacheDirectory, PackCacheLocation, PackCachePolicy,
};
use instrumentation::PointName;
use instrumentation::recording::Recorder;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_programs::load::types::{ProgramBasesView, ProgramCutView, ProgramEmitView};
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
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: PackCacheDirectory::from(dir.path().to_path_buf()),
            build: PackBuild::Explicit(LoadBuildIdentity::from(String::from("test-build"))),
        }),
        Arc::new(AtomicUsize::new(0_usize)),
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
    assert!(empty.0.is_empty());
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
    assert_eq!(loaded.0.len(), 2_usize);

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
        let [item] = results.0.as_slice() else {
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
        let key_calls = Arc::new(AtomicUsize::new(0_usize));
        let adapter = fixtures::cached_adapter(
            loader.clone(),
            policy,
            Arc::clone(&key_calls),
            recorder.clone(),
        );
        assert_eq!(adapter.load(LoadGroups { groups: &groups }).0.len(), 1);
        assert_eq!(loader.seen.lock().expect("seen loads").len(), 1);
        assert_eq!(key_calls.load(Ordering::SeqCst), 0_usize);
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
fn miss_writes_pack_hit_skips_loader_and_corrupt_pack_recovers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = LoadBuildIdentity::from(String::from("build-v1"));
    let (loader, calls) = fixtures::counting_real_load();
    let recorder = Recorder::default();
    let key_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = fixtures::cached_adapter(
        loader,
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        Arc::clone(&key_calls),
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

    let first = adapter.load(LoadGroups { groups: &[group] });
    assert!(first.0[0].refused.is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 1_usize);
    assert_eq!(
        fixtures::group_outcome_count(&recorder, LoadOutcome::Miss),
        1_u64
    );
    assert_eq!(
        fixtures::group_outcome_count(&recorder, LoadOutcome::Hit),
        0_u64
    );

    let key = super::schemas::hash_canonical_key(&fixtures::test_group_key(&build, &group).0);
    let pack_path = writer::pack_file_path(&cache_dir, key);
    let frame = fs::read(&pack_path).expect("persisted pack");

    let second = adapter.load(LoadGroups { groups: &[group] });
    assert!(second.0[0].refused.is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 1_usize);
    assert_eq!(
        fixtures::group_outcome_count(&recorder, LoadOutcome::Hit),
        1_u64
    );
    assert_eq!(key_calls.load(Ordering::SeqCst), 2_usize);

    fs::write(&pack_path, b"corrupted bytes").expect("corrupt pack file");
    let third = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 2_usize);
    assert!(third.0[0].refused.is_empty());
    assert_eq!(fs::read(&pack_path).expect("repaired pack"), frame);

    let _fourth = adapter.load(LoadGroups { groups: &[group] });
    assert_eq!(calls.load(Ordering::SeqCst), 2_usize);
}

#[test]
fn refused_rules_are_never_cached() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache_dir = PackCacheDirectory::from(dir.path().to_path_buf());
    let build = LoadBuildIdentity::from(String::from("build-v1"));
    let (loader, calls) = fixtures::counting_real_load();
    let adapter = fixtures::cached_adapter(
        loader,
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        Arc::new(AtomicUsize::new(0_usize)),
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
        !res.0[0].refused.is_empty(),
        "missing rule text must be refused"
    );
    assert!(
        !writer::pack_file_path(
            &cache_dir,
            super::schemas::hash_canonical_key(&fixtures::test_group_key(&build, &bad_group).0),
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
    let build = LoadBuildIdentity::from(String::from("build-v1"));
    let (loader, _calls) = fixtures::counting_real_load();
    let adapter = fixtures::cached_adapter(
        loader,
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: cache_dir.clone(),
            build: PackBuild::Explicit(build.clone()),
        }),
        Arc::new(AtomicUsize::new(0_usize)),
        NoopInstruments,
    );
    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
    let languages = [fixtures::sample_language()];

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
        let key = super::schemas::hash_canonical_key(&fixtures::test_group_key(&build, &group).0);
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
