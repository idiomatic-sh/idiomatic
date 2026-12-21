//! Behavioral, atomic persistence, locking, permissions, error, and instrumentation proofs for
//! `CacheFileAdapter`.
use super::constants::{
    CHECKSUM_BYTES, CORRUPT_CHECKSUM_MESSAGE, CORRUPT_TOO_SHORT_MESSAGE, CORRUPT_TRUNCATED_MESSAGE,
    FINDINGS_FILE, LOCK_FILE, TEMP_FILE_PREFIX, TEMP_FILE_SUFFIX,
};
use super::writer;
use crate::cases_test::SplitMix64;
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheFailure, CacheLocation, CachePoint, Kept,
    KeptEntry, KeptKey, KeptRecord, KeptScope, ScopeLookup,
};
use instrumentation::PointName;
use instrumentation::recording::Recorder;
use std::fs;
use std::io::ErrorKind;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::Arc;

/// Verifies that persisted `findings.bin` is readable beyond owner-only `0o600` on Unix hosts.
#[cfg(unix)]
fn assert_shared_readable_mode(path: &Path) {
    let meta = fs::metadata(path).expect("findings.bin metadata readable");
    let mode = meta.permissions().mode() & 0o777;
    assert_ne!(
        mode & 0o044,
        0,
        "persisted findings.bin must not be 0600-only; got mode {mode:#o}"
    );
}

/// No-op on non-Unix hosts where POSIX mode bits do not exist.
#[cfg(not(unix))]
fn assert_shared_readable_mode(_path: &Path) {}

/// Builds a scope entry keyed by `seed`.
fn entry(seed: u8) -> KeptEntry {
    KeptEntry {
        key: KeptKey([seed; 16]),
        scope: KeptScope {
            whole: KeptRecord::from(vec![seed; 3]),
        },
    }
}

#[test]
fn passes_contract_and_retaining_suite() {
    let dir = tempfile::tempdir().expect("tempdir created");
    let location = CacheLocation {
        directory: CacheDirectory(dir.path().to_path_buf()),
        build: CacheBuild::Explicit(BuildIdentity::from("contract-build")),
    };
    let adapter = super::factory::new(location, NoopInstruments);
    crate::outbound::cache::fixtures::contract::check(&adapter);

    let dir_two = tempfile::tempdir().expect("second tempdir created");
    let location_two = CacheLocation {
        directory: CacheDirectory(dir_two.path().to_path_buf()),
        build: CacheBuild::Explicit(BuildIdentity::from("contract-build")),
    };
    let built = super::factory::new(location_two, NoopInstruments);
    crate::outbound::cache::fixtures::contract::check_retaining(&built);
}

#[test]
fn running_build_is_deterministic_and_persists_across_instances() {
    let first = writer::running_build().expect("running build succeeds");
    let second = writer::running_build().expect("second running build succeeds");
    assert_eq!(first, second);
    assert!(!first.0.is_empty());

    let dir = tempfile::tempdir().expect("tempdir created");
    let writer = super::factory::new(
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

    assert_shared_readable_mode(&dir.path().join(FINDINGS_FILE));

    let reader = super::factory::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Running,
        },
        NoopInstruments,
    );
    assert_eq!(reader.read().expect("read succeeds"), kept);
}

#[test]
fn corrupt_and_other_build_files_read_empty_with_corrupt_outcome_and_unchanged_is_noop() {
    let dir = tempfile::tempdir().expect("tempdir created");
    let build_a = super::factory::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-a")),
        },
        NoopInstruments,
    );
    let build_b = super::factory::new(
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
    let metered = super::factory::new(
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

    // Corrupt file cleanly reads empty and records the distinct `corrupt` outcome.
    let findings_path = dir.path().join(FINDINGS_FILE);
    fs::write(&findings_path, b"corrupt-bytes").expect("corrupt bytes written");
    let corrupt_recorder = Recorder::default();
    let corrupt_reader = super::factory::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-a")),
        },
        corrupt_recorder.clone(),
    );
    assert_eq!(
        corrupt_reader.read().expect("corrupt store reads empty"),
        Kept::default()
    );
    let corrupt_snap = corrupt_recorder.snapshot().expect("balanced corrupt read");
    let has_corrupt_outcome = corrupt_snap.threads.values().any(|thread| {
        thread
            .points
            .get("cache.read")
            .and_then(|pt| pt.outcomes.get("corrupt"))
            .copied()
            .unwrap_or(0_u64)
            >= 1_u64
    });
    assert!(
        has_corrupt_outcome,
        "corrupt findings.bin must record distinct `corrupt` outcome on cache.read"
    );
}

#[test]
fn keep_refuses_corrupt_store_and_replaces_other_build() {
    let dir = tempfile::tempdir().expect("tempdir created");
    let findings_path = dir.path().join(FINDINGS_FILE);
    fs::write(&findings_path, b"corrupt-bytes").expect("corrupt bytes written");
    let kept = Kept {
        scopes: vec![entry(3_u8)],
    };
    let adapter = super::factory::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-a")),
        },
        NoopInstruments,
    );

    // keep() must surface corruption explicitly as CacheError::Unwritable without clobbering bytes.
    let keep_err = adapter
        .keep(&kept)
        .expect_err("keep() must not swallow corrupt findings.bin");
    assert!(
        matches!(
            &keep_err,
            CacheError::Unwritable { reason, .. } if reason.as_ref().contains("corrupt")
        ),
        "expected corrupt CacheError::Unwritable on keep(), got {keep_err:?}"
    );
    assert_eq!(
        fs::read(&findings_path).expect("corrupt findings.bin still readable"),
        b"corrupt-bytes",
        "keep() must leave corrupt findings.bin untouched when refusing to overwrite"
    );

    // Valid cache belonging to a different build is still cleanly replaced on keep().
    let other_build_dir = tempfile::tempdir().expect("other build tempdir");
    let writer_a = super::factory::new(
        CacheLocation {
            directory: CacheDirectory(other_build_dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-a")),
        },
        NoopInstruments,
    );
    let writer_b = super::factory::new(
        CacheLocation {
            directory: CacheDirectory(other_build_dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-b")),
        },
        NoopInstruments,
    );
    writer_a.keep(&kept).expect("build-a write succeeds");
    let kept_b = Kept {
        scopes: vec![entry(9_u8)],
    };
    writer_b
        .keep(&kept_b)
        .expect("build-b keep cleanly replaces another valid build's cache");
    assert_eq!(writer_b.read().expect("build-b reads back"), kept_b);

    // An intact checksummed Ryo cache file with a different framing revision (`RYCF\x02`) is
    // replaced as OtherBuild, whereas unknown magic (`NOPE\x01`) is refused as Corrupt.
    let mut future_rev = blake3::hash(b"RYCF\x02payload").as_bytes().to_vec();
    future_rev.extend_from_slice(b"RYCF\x02payload");
    fs::write(other_build_dir.path().join(FINDINGS_FILE), &future_rev)
        .expect("write future revision cache");
    writer_b
        .keep(&kept_b)
        .expect("intact different-revision RYCF store must be replaced cleanly on keep()");
    assert_eq!(
        writer_b.read().expect("read after revision replace"),
        kept_b
    );

    let mut unknown_magic = blake3::hash(b"NOPE\x01payload").as_bytes().to_vec();
    unknown_magic.extend_from_slice(b"NOPE\x01payload");
    fs::write(other_build_dir.path().join(FINDINGS_FILE), &unknown_magic)
        .expect("write unknown magic cache");
    let magic_err = writer_b
        .keep(&kept_b)
        .expect_err("unknown magic must be refused as Corrupt without clobbering");
    assert!(matches!(magic_err, CacheError::Unwritable { .. }));
    assert_eq!(
        fs::read(other_build_dir.path().join(FINDINGS_FILE)).expect("read untouched"),
        unknown_magic
    );
}

#[cfg(unix)]
#[test]
fn unreadable_findings_file_degrades_to_empty_with_unreadable_outcome() {
    let dir = tempfile::tempdir().expect("tempdir created");
    let findings_path = dir.path().join(FINDINGS_FILE);
    // Making findings.bin a directory guarantees read() fails with EISDIR even when running as root.
    fs::create_dir_all(&findings_path).expect("findings.bin created as directory");

    let recorder = Recorder::default();
    let adapter = super::factory::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-unreadable")),
        },
        recorder.clone(),
    );
    let read_result = adapter
        .read()
        .expect("unreadable findings.bin must degrade to empty store instead of error");
    assert_eq!(read_result, Kept::default());

    let snap = recorder.snapshot().expect("balanced unreadable read");
    let has_unreadable_outcome = snap.threads.values().any(|thread| {
        thread
            .points
            .get("cache.read")
            .and_then(|pt| pt.outcomes.get("unreadable"))
            .copied()
            .unwrap_or(0_u64)
            >= 1_u64
    });
    assert!(
        has_unreadable_outcome,
        "unreadable findings.bin must record distinct `unreadable` outcome on cache.read"
    );

    let keep_err = adapter
        .keep(&Kept {
            scopes: vec![entry(5_u8)],
        })
        .expect_err("keep() must surface unreadable findings.bin as CacheError::Unwritable");
    assert!(
        matches!(&keep_err, CacheError::Unwritable { .. }),
        "expected CacheError::Unwritable on unreadable findings.bin, got {keep_err:?}"
    );
}

#[test]
fn reports_unreadable_unwritable_and_unidentified_errors() {
    let dir = tempfile::tempdir().expect("tempdir created");
    let regular_file = dir.path().join("not-a-dir");
    fs::write(&regular_file, b"plain").expect("regular file written");

    let bad_dir = CacheDirectory(regular_file.clone());
    let adapter = super::factory::new(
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

    let unid_dir = tempfile::tempdir().expect("unid tempdir created");
    let unid_adapter = super::factory::new(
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
fn caps_at_max_kept_scopes_and_serializes_concurrent_writers() {
    let dir = tempfile::tempdir().expect("tempdir created");
    let adapter = Arc::new(super::factory::new(
        CacheLocation {
            directory: CacheDirectory(dir.path().to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("build-cap")),
        },
        NoopInstruments,
    ));

    // Concurrent writers across threads must not lose each other's scopes under findings.lock.
    std::thread::scope(|scope| {
        for seed in 10_u8..16_u8 {
            let shared = Arc::clone(&adapter);
            let _handle = scope.spawn(move || {
                shared
                    .keep(&Kept {
                        scopes: vec![entry(seed)],
                    })
                    .expect("concurrent keep succeeds");
            });
        }
    });
    let after_concurrent = adapter.read().expect("read after concurrent keeps");
    assert_eq!(
        after_concurrent.scopes.len(),
        6_usize,
        "all 6 concurrent writers' scopes must survive advisory-locked read-merge-write"
    );

    // Writing 9 distinct scopes evicts oldest down to MAX_KEPT_SCOPES.
    let nine = Kept {
        scopes: (0_u8..9_u8).map(entry).collect(),
    };
    adapter.keep(&nine).expect("keep succeeds");
    let loaded = adapter.read().expect("read succeeds");
    assert_eq!(loaded.scopes.len(), MAX_KEPT_SCOPES);
    assert_eq!(loaded.scopes[0].key, KeptKey([1_u8; 16]));
    assert_ne!(
        ScopeLookup::Missing,
        ScopeLookup::Found(&loaded.scopes[0].scope)
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StoreFault {
    Torn,
    Checksum,
    Payload,
    Trailing,
    RehashedTrailing,
    NewBuild,
    Leftover,
    Unwritable,
}

#[derive(Debug, PartialEq, Eq)]
struct StoreStep {
    fault: StoreFault,
    damaged: Vec<u8>,
    refusal: Option<CacheFailure>,
    recovered: Vec<u8>,
}

fn damage_store(fault: StoreFault, bytes: &mut Vec<u8>, random: &mut SplitMix64) {
    match fault {
        StoreFault::Torn => bytes.truncate(random.index(bytes.len())),
        StoreFault::Checksum | StoreFault::Payload => {
            let (checksum, payload) = bytes.split_at_mut(CHECKSUM_BYTES);
            let target = if fault == StoreFault::Checksum {
                checksum
            } else {
                payload
            };
            target[random.index(target.len())] ^= 1_u8 << random.index(8);
        }
        StoreFault::Trailing | StoreFault::RehashedTrailing => {
            bytes.extend_from_slice(&random.draw().to_le_bytes()[..=random.index(8)]);
            if fault == StoreFault::RehashedTrailing {
                let (checksum, payload) = bytes.split_at_mut(CHECKSUM_BYTES);
                checksum.copy_from_slice(blake3::hash(payload).as_bytes());
            }
        }
        StoreFault::NewBuild | StoreFault::Leftover | StoreFault::Unwritable => {
            panic!("expected wire damage")
        }
    }
}

/// Deny writes to the directory. If permissions can be bypassed, obstruct
/// the lock path so that even a privileged writer must report failure.
fn refuse_store_write(
    directory: &Path,
    adapter: &impl CacheOutboundPort,
    update: &Kept,
) -> CacheError {
    let lock = directory.join(LOCK_FILE);
    fs::remove_file(&lock).expect("release lock path");
    #[cfg(unix)]
    let permissions = fs::metadata(directory)
        .expect("cache metadata")
        .permissions();
    #[cfg(unix)]
    {
        let mut read_only = permissions.clone();
        read_only.set_readonly(true);
        fs::set_permissions(directory, read_only).expect("read only");
    }
    let obstructed = match fs::create_dir_all(&lock) {
        Ok(()) => true,
        Err(err) => {
            assert_eq!(err.kind(), ErrorKind::PermissionDenied);
            false
        }
    };
    let result = adapter.keep(update);
    #[cfg(unix)]
    fs::set_permissions(directory, permissions).expect("restore directory");
    if obstructed {
        fs::remove_dir(lock).expect("restore lock path");
    }
    result.expect_err("blocked write")
}

fn assert_corrupt_store(
    reader: &impl CacheOutboundPort,
    directory: &CacheDirectory,
    update: &Kept,
    fault: StoreFault,
    damaged: &[u8],
) -> CacheFailure {
    assert_eq!(reader.read().expect("cold miss"), Kept::default());
    let err = reader
        .keep(update)
        .expect_err("only intact stores may be replaced");
    let CacheError::Unwritable {
        directory: failed,
        reason,
    } = err
    else {
        panic!("expected corrupt refusal for {fault:?}");
    };
    assert_eq!(&failed, directory);
    let message = if damaged.len() < CHECKSUM_BYTES {
        CORRUPT_TOO_SHORT_MESSAGE
    } else if fault == StoreFault::RehashedTrailing {
        CORRUPT_TRUNCATED_MESSAGE
    } else {
        CORRUPT_CHECKSUM_MESSAGE
    };
    assert_eq!(reason.as_ref(), message, "{fault:?}");
    assert_eq!(
        fs::read(directory.0.join(FINDINGS_FILE)).expect("preserved damage"),
        damaged
    );
    reason
}

fn store_schedule(seed: u64) -> Vec<StoreStep> {
    let mut random = SplitMix64(seed);
    let mut faults = [
        StoreFault::Torn,
        StoreFault::Checksum,
        StoreFault::Payload,
        StoreFault::Trailing,
        StoreFault::RehashedTrailing,
        StoreFault::NewBuild,
        StoreFault::Leftover,
        StoreFault::Unwritable,
    ];
    random.shuffle(&mut faults);
    let dir = tempfile::tempdir().expect("cache directory");
    let file = dir.path().join(FINDINGS_FILE);
    let directory = CacheDirectory(dir.path().to_path_buf());
    let open = |build: &str| {
        super::factory::new(
            CacheLocation {
                directory: directory.clone(),
                build: CacheBuild::Explicit(BuildIdentity::from(build)),
            },
            NoopInstruments,
        )
    };
    let mut active = open("first");
    let mut alternate = open("second");
    let mut expected = Kept {
        scopes: vec![entry(0)],
    };
    active.keep(&expected).expect("initial store");
    let mut trace = Vec::new();
    for (step, fault) in faults.into_iter().enumerate() {
        let update = Kept {
            scopes: vec![entry(u8::try_from(step + 1).expect("small schedule"))],
        };
        let original = fs::read(&file).expect("valid snapshot");
        let mut damaged = original.clone();
        let mut refusal = None;
        match fault {
            StoreFault::NewBuild => {
                std::mem::swap(&mut active, &mut alternate);
                expected.scopes.clear();
            }
            StoreFault::Leftover => {
                let stale = dir
                    .path()
                    .join(format!("{TEMP_FILE_PREFIX}{seed}{TEMP_FILE_SUFFIX}"));
                fs::rename(&file, &stale).expect("leave only an uncommitted snapshot");
                expected.scopes.clear();
            }
            StoreFault::Unwritable => {
                let err = refuse_store_write(dir.path(), &active, &update);
                let CacheError::Unwritable {
                    directory: failed,
                    reason,
                } = err
                else {
                    panic!("expected write refusal for seed {seed}");
                };
                assert_eq!(failed, directory);
                refusal = Some(reason);
                assert_eq!(fs::read(&file).expect("preserved snapshot"), original);
            }
            StoreFault::Checksum
            | StoreFault::Payload
            | StoreFault::Torn
            | StoreFault::Trailing
            | StoreFault::RehashedTrailing => {
                damage_store(fault, &mut damaged, &mut random);
                fs::write(&file, &damaged).expect("inject wire fault");
                let reason = assert_corrupt_store(&active, &directory, &update, fault, &damaged);
                let other = assert_corrupt_store(&alternate, &directory, &update, fault, &damaged);
                assert_eq!(reason, other, "seed {seed} {fault:?}");
                refusal = Some(reason);
                fs::remove_file(&file).expect("discard diagnosed corruption");
                expected.scopes.clear();
            }
        }
        assert_eq!(
            active.read().expect("before recovery"),
            expected,
            "seed {seed} {fault:?}"
        );
        active.keep(&update).expect("recover");
        expected.scopes.extend(update.scopes);
        assert_eq!(
            active.read().expect("after recovery"),
            expected,
            "seed {seed} {fault:?}"
        );
        assert_eq!(alternate.read().expect("other build"), Kept::default());
        trace.push(StoreStep {
            fault,
            damaged,
            refusal,
            recovered: fs::read(&file).expect("snapshot"),
        });
    }
    trace
}

#[test]
fn seeded_store_faults_replay_exactly_and_recover() {
    for seed in 0..32 {
        assert_eq!(store_schedule(seed), store_schedule(seed), "seed {seed}");
    }
}
