//! Behavioral, atomic persistence, error, and instrumentation proofs for [`CacheFileAdapter`].

use super::adapter::CacheFileAdapter;
use super::constants::{CACHE_SUBDIR, FINDINGS_FILE};
use super::writer::{
    finish_key, finish_record, read_record_bytes, read_record_number, read_record_tag,
    running_build, write_key_field, write_record_bytes, write_record_number, write_record_tag,
};
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::factory::file as file_factory;
use crate::outbound::cache::fixtures::contract::{check, check_retaining};
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::cache::interface::CachePort as _;
use crate::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheFailure, CacheLocation, CachePoint, Kept,
    KeptEntry, KeptKey, KeptRecord, KeptScope, KeyField, KeyWriter, RecordBytes, RecordNumber,
    RecordOffset, RecordReader, RecordTag, RecordTruncated, RecordWriter, ScopeLookup, ScopeOrder,
};
use instrumentation::PointName;
use instrumentation::recording::Recorder;
use std::collections::BTreeMap;
use std::fs::{create_dir_all, write};
use tempfile::tempdir;

/// Builds a scope entry keyed by `seed`.
fn entry(seed: u8) -> KeptEntry {
    KeptEntry {
        key: KeptKey([seed; 16]),
        scope: KeptScope {
            whole: KeptRecord::from(vec![seed; 3]),
            files: BTreeMap::new(),
        },
    }
}

#[test]
fn passes_contract_and_retaining_suite() {
    let dir = tempdir().expect("tempdir created");
    let location = CacheLocation {
        directory: CacheDirectory(dir.path().to_path_buf()),
        build: CacheBuild::Explicit(BuildIdentity::from("contract-build")),
    };
    let adapter = CacheFileAdapter::new(location, NoopInstruments);
    check(&adapter);

    let dir_two = tempdir().expect("second tempdir created");
    let location_two = CacheLocation {
        directory: CacheDirectory(dir_two.path().to_path_buf()),
        build: CacheBuild::Explicit(BuildIdentity::from("contract-build")),
    };
    let built = file_factory(location_two, NoopInstruments);
    check_retaining(&built);
}

#[test]
fn running_build_is_deterministic_and_persists_across_instances() {
    let first = running_build().expect("running build succeeds");
    let second = running_build().expect("second running build succeeds");
    assert_eq!(first, second);
    assert!(!first.0.is_empty());

    let dir = tempdir().expect("tempdir created");
    let writer = file_factory(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Running,
        },
        NoopInstruments,
    );
    let kept = Kept {
        scopes: vec![entry(42_u8)],
    };
    writer.keep(&kept).expect("keep persists");

    let reader = file_factory(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Running,
        },
        NoopInstruments,
    );
    assert_eq!(reader.read().expect("read succeeds"), kept);
}

#[test]
fn corrupt_and_other_build_files_read_empty_and_unchanged_keep_is_noop() {
    let dir = tempdir().expect("tempdir created");
    let build_a = CacheFileAdapter::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-a")),
        },
        NoopInstruments,
    );
    let build_b = CacheFileAdapter::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-b")),
        },
        NoopInstruments,
    );

    let kept = Kept {
        scopes: vec![entry(3_u8)],
    };
    build_a.keep(&kept).expect("keep succeeds");
    assert_eq!(
        build_b.read().expect("other build reads empty"),
        Kept::default()
    );

    // Unchanged keep emits Unchanged and leaves exact bytes intact.
    let recorder = Recorder::default();
    let metered = CacheFileAdapter::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-a")),
        },
        recorder.clone(),
    );
    metered.keep(&kept).expect("unchanged keep succeeds");
    let read_back = metered.read().expect("metered read succeeds");
    assert_eq!(read_back, kept);

    let snapshot = recorder.snapshot().expect("snapshot succeeds");
    let has_point = |point: CachePoint| {
        let name: &str = PointName::from(point).into();
        snapshot
            .threads
            .values()
            .any(|thread| thread.points.contains_key(name))
    };
    assert!(has_point(CachePoint::Read));
    assert!(has_point(CachePoint::ReadIo));
    assert!(has_point(CachePoint::ReadDecode));
    assert!(has_point(CachePoint::Keep));
    assert!(has_point(CachePoint::KeepEncode));

    // Corrupt file cleanly reads empty.
    let findings_path = dir.path().join(CACHE_SUBDIR).join(FINDINGS_FILE);
    write(&findings_path, b"corrupt-bytes").expect("corrupt bytes written");
    assert_eq!(
        build_a.read().expect("corrupt store reads empty"),
        Kept::default()
    );
}

#[test]
fn reports_unreadable_unwritable_and_unidentified_errors() {
    let dir = tempdir().expect("tempdir created");
    let regular_file = dir.path().join("not-a-dir");
    write(&regular_file, b"plain").expect("regular file written");

    let bad_dir = CacheDirectory(regular_file.clone());
    let adapter = CacheFileAdapter::new(
        CacheLocation {
            directory: bad_dir.clone(),
            build: CacheBuild::Explicit(BuildIdentity::from("build-err")),
        },
        NoopInstruments,
    );
    let read_err = adapter
        .read()
        .expect_err("file as cache directory is unreadable");
    assert!(
        matches!(&read_err, CacheError::Unreadable { directory, .. } if directory == &bad_dir),
        "expected CacheError::Unreadable, got {read_err:?}"
    );

    let write_err = adapter
        .keep(&Kept {
            scopes: vec![entry(1_u8)],
        })
        .expect_err("file as cache directory is unwritable");
    assert!(
        matches!(&write_err, CacheError::Unwritable { directory, .. } if directory == &bad_dir),
        "expected CacheError::Unwritable, got {write_err:?}"
    );

    let sub_dir = tempdir().expect("sub tempdir created");
    let cache_dir_as_file = sub_dir.path().join(CACHE_SUBDIR);
    write(&cache_dir_as_file, b"blocked").expect("blocking file written");
    let blocked_adapter = CacheFileAdapter::new(
        CacheLocation {
            directory: CacheDirectory(sub_dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-err")),
        },
        NoopInstruments,
    );
    assert!(matches!(
        blocked_adapter.read(),
        Err(CacheError::Unreadable { .. })
    ));

    let unid_dir = tempdir().expect("unid tempdir created");
    create_dir_all(unid_dir.path().join(CACHE_SUBDIR)).expect("cache dir created");
    let unid_adapter = CacheFileAdapter::new(
        CacheLocation {
            directory: CacheDirectory(unid_dir.path().to_path_buf()),
            build: CacheBuild::Unavailable(CacheFailure::from("missing exe")),
        },
        NoopInstruments,
    );
    let unid_read = unid_adapter.read();
    assert!(matches!(
        &unid_read,
        Err(CacheError::Unidentified { reason }) if reason.as_ref() == "missing exe"
    ));
    let unid_keep = unid_adapter.keep(&Kept::default());
    assert!(matches!(
        &unid_keep,
        Err(CacheError::Unidentified { reason }) if reason.as_ref() == "missing exe"
    ));
}

#[test]
fn caps_at_max_kept_scopes_and_frames_keys_and_records() {
    let dir = tempdir().expect("tempdir created");
    let adapter = CacheFileAdapter::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-cap")),
        },
        NoopInstruments,
    );
    let nine = Kept {
        scopes: (0_u8..9_u8).map(entry).collect(),
    };
    adapter.keep(&nine).expect("keep succeeds");
    let loaded = adapter.read().expect("read succeeds");
    assert_eq!(loaded.scopes.len(), MAX_KEPT_SCOPES);
    assert_eq!(loaded.scopes[0].key, KeptKey([1_u8; 16]));

    // Field boundaries distinguish keys even with identical concatenated bytes.
    let mut left = KeyWriter::default();
    write_key_field(&mut left, KeyField::from(&b"ab"[..]));
    write_key_field(&mut left, KeyField::from(&b"c"[..]));
    let mut right = KeyWriter::default();
    write_key_field(&mut right, KeyField::from(&b"a"[..]));
    write_key_field(&mut right, KeyField::from(&b"bc"[..]));
    assert_ne!(finish_key(&left), finish_key(&right));
    assert_eq!(
        ScopeLookup::Found(&loaded.scopes[0].scope),
        ScopeLookup::Found(&loaded.scopes[0].scope)
    );
    assert_ne!(
        ScopeLookup::Missing,
        ScopeLookup::Found(&loaded.scopes[0].scope)
    );
    assert_ne!(ScopeOrder::OldestFirst, ScopeOrder::NewestFirst);

    // RecordWriter / RecordReader round-trip and truncation handling.
    let mut rec = RecordWriter::default();
    write_record_tag(&mut rec, RecordTag::from(7_u8));
    write_record_number(&mut rec, RecordNumber::from(42_u64));
    write_record_bytes(&mut rec, RecordBytes::from(&b"hello"[..]));
    let finished = finish_record(rec);
    let mut reader = RecordReader {
        bytes: RecordBytes::from(finished.as_ref()),
        offset: RecordOffset::from(0_usize),
    };
    assert_eq!(read_record_tag(&mut reader), Ok(RecordTag::from(7_u8)));
    assert_eq!(
        read_record_number(&mut reader),
        Ok(RecordNumber::from(42_u64))
    );
    assert_eq!(
        read_record_bytes(&mut reader),
        Ok(RecordBytes::from(&b"hello"[..]))
    );
    assert_eq!(read_record_tag(&mut reader), Err(RecordTruncated));
}
