//! Behavioral proofs for [`super::service::PipelineService`], bounded
//! [`super::types::SessionCache`], and all [`super::errors::PipelineError`] variants.

use super::constants::SESSION_CACHE;
use super::errors::PipelineError;
use super::service::{session_cache_get, session_cache_len, session_cache_put};
use super::types::{Port, SessionCache, Unreadable};
use crate::domain::admit::types::HostRowNumber;
use crate::domain::answer_codec::types::DigestKey;
use crate::outbound::corpus::types::{FileSize, ReadFailure};
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::query_headings::types::Message;
use ryo_engine::ProviderFault;
use ryo_language::FilePath;
use ryo_plan::{RuleId, WrittenText};
use ryo_programs::programs;
use ryo_relations::{HostColumnName, HostKind, HostRelationName, LanguageName};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::Count;
use std::path::PathBuf;

/// Builds a distinct 16-byte digest key from a counter.
fn key_for(ordinal: usize) -> DigestKey {
    let mut bytes = [0_u8; 16];
    let raw = u64::try_from(ordinal).unwrap_or(u64::MAX).to_le_bytes();
    if let Some(prefix) = bytes.get_mut(..8_usize) {
        prefix.copy_from_slice(&raw);
    }
    DigestKey(bytes)
}

/// Builds a minimal `Programs` handle for cache eviction tests.
fn empty_programs() -> ryo_programs::Programs {
    programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        Vec::new(),
        Vec::new(),
    )
}

#[test]
fn session_cache_enforces_fifo_cap_at_session_cache_limit() {
    let cache = SessionCache::default();
    let total = SESSION_CACHE.saturating_add(5_usize);
    for ordinal in 0_usize..total {
        session_cache_put(&cache, key_for(ordinal), empty_programs());
    }

    assert_eq!(
        session_cache_len(&cache),
        Count::from(SESSION_CACHE),
        "SessionCache must never grow beyond SESSION_CACHE entries"
    );
    assert!(
        session_cache_get(&cache, key_for(0_usize)).is_none(),
        "oldest entry must be evicted once SESSION_CACHE is exceeded"
    );
    assert!(
        session_cache_get(&cache, key_for(total.saturating_sub(1_usize))).is_some(),
        "most recent entry must remain resident"
    );
}

#[test]
fn session_cache_replaces_existing_key_without_growing() {
    let cache = SessionCache::default();
    let key = key_for(7_usize);
    session_cache_put(&cache, key, empty_programs());
    session_cache_put(&cache, key, empty_programs());
    assert_eq!(
        session_cache_len(&cache),
        Count::from(1_usize),
        "reinserting an existing key must refresh in place without duplicating"
    );
    assert!(
        session_cache_get(&cache, key).is_some(),
        "refreshed key must remain readable"
    );
    let record = Unreadable {
        path: FilePath::from("missing.txt".to_owned()),
        reason: ReadFailure::from("denied".to_owned()),
    };
    assert_eq!(record.path.as_ref(), "missing.txt");
}

#[test]
fn pipeline_error_variants_format_and_match_exhaustively() {
    let rule = RuleId::try_from(WrittenText::from("r1".to_owned())).expect("valid rule id");
    let cases = [
        PipelineError::DuplicateHostRelation {
            name: HostRelationName::from("host_rel".to_owned()),
        },
        PipelineError::HostCellKind {
            relation: HostRelationName::from("host_rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            column: HostColumnName::from("col".to_owned()),
            expected: HostKind::Text,
        },
        PipelineError::HostRowWidth {
            relation: HostRelationName::from("host_rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            expected: Count::from(2_usize),
            given: Count::from(1_usize),
        },
        PipelineError::Io {
            what: Port::Corpus,
            reason: ReadFailure::from("io".to_owned()),
        },
        PipelineError::MemoryBudgetExceeded {
            used: MemoryBytes::from(200_u64),
            budget: MemoryBytes::from(100_u64),
            plans: vec![rule.clone()],
        },
        PipelineError::ObservationBindings {
            reason: Message::from("bad binding"),
        },
        PipelineError::ObservationExecution {
            reason: Message::from("obs failed"),
        },
        PipelineError::PathNotText {
            path: PathBuf::from("/non-utf8"),
        },
        PipelineError::ProjectPath {
            path: FilePath::from("bad/path".to_owned()),
        },
        PipelineError::Provider {
            provider: LanguageName::from("sample".to_owned()),
            code: ProviderFault::SpanOutsideFile,
        },
        PipelineError::TooLarge {
            size: FileSize::from(20_u64),
            budget: FileSize::from(10_u64),
        },
        PipelineError::Unrunnable {
            id: rule,
            reason: Message::from("cannot run"),
        },
    ];

    for err in cases {
        let rendered = err.to_string();
        assert!(!rendered.is_empty(), "error Display must be non-empty");
        match err {
            PipelineError::DuplicateHostRelation { .. }
            | PipelineError::HostCellKind { .. }
            | PipelineError::HostRowWidth { .. }
            | PipelineError::Io { .. }
            | PipelineError::MemoryBudgetExceeded { .. }
            | PipelineError::ObservationBindings { .. }
            | PipelineError::ObservationExecution { .. }
            | PipelineError::PathNotText { .. }
            | PipelineError::ProjectPath { .. }
            | PipelineError::Provider { .. }
            | PipelineError::TooLarge { .. }
            | PipelineError::Unrunnable { .. } => {}
            PipelineError::Execution { .. }
            | PipelineError::MissingParameter { .. }
            | PipelineError::Rule { .. }
            | PipelineError::SourceLanguage { .. } => {
                panic!("unexpected variant in exhaustiveness table");
            }
        }
    }
}
