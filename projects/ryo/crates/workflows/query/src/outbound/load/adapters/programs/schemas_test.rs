//! What the schemas of this adapter accept and refuse, one row of `CASES` for each input.

use super::super::concepts::frame_codec::interface::FrameCodecServicePort as _;
use super::super::constants::PACK_FILE_HEADER;
use super::super::fixtures;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::outbound::load::fixtures::fake;
use crate::outbound::load::types::{EncodedPack, PackBuildIdentity, PackFrameFault, PackGroupKey};
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_programs::load::interface::LoadServicePort as _;
use ryo_programs::load::types::{
    LinkedLanguage, LoadRequest, PackSource, ProgramAbsentWordView, ProgramSymbolsView, Programs,
    RelationSupply, RuleSource, Supply,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::QueryText;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_symbols::lookup::types::TextCount;

/// Input frame and verification identity for one `.ryopack` schema test case.
struct SchemaCaseInput {
    /// Raw checksummed `.ryopack` bytes.
    bytes: Vec<u8>,
    /// Expected build identity verified during decode.
    build: PackBuildIdentity,
    /// Expected 32-byte group key verified during decode.
    key: PackGroupKey,
}

/// Input type alias required by the `schemas-test` template.
type Input = SchemaCaseInput;

/// Summary of a decoded [`Programs`] compared by equality in `CASES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DecodedPackSummary {
    /// Number of interned words in the restored symbol dictionary.
    symbol_count: u64,
    /// Reserved absent word ordinal.
    absent_raw: u32,
}

/// Decoded summary returned on accepted inputs.
type Value = DecodedPackSummary;

/// Schema rejection error returned on refused inputs.
type Failure = PackFrameFault;

/// Compiles one valid rule into a real [`Programs`] value.
fn sample_programs() -> Programs {
    let loader = fake::real_loader(Off);
    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
    let rule_id = RuleId::try_from(WrittenText::from(String::from("r0"))).expect("rule id");
    let text = RuleText::Written(QueryText::from(String::from(
        "let items = select id, kind, text, file, span from \"syntax-tree\" where kind = \"entry\";\nemit items subject \"file\" key(\"span\");",
    )));
    let rules = [RuleSource {
        rule: &rule_id,
        role: RuleRole::Emits,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let languages = [LinkedLanguage {
        vocabulary: KindVocabulary {
            language: LanguageName::from(String::from("sample")),
            kinds: vec![KindWord::from(String::from("entry"))],
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        supplies: vec![RelationSupply {
            relation: Relation::SyntaxTree,
            supply: Supply::Tree,
        }],
        declares: Vec::new(),
    }];
    let compiled = loader.load(LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &languages,
    });
    assert!(compiled.refused.is_empty(), "sample rule compiles cleanly");
    compiled.programs
}

/// Frames `body` with its valid leading `blake3` checksum.
fn frame_body(body: &[u8]) -> Vec<u8> {
    let mut framed = blake3::hash(body).as_bytes().to_vec();
    framed.extend_from_slice(body);
    framed
}

/// Builds a valid encoded `.ryopack` frame for `(build, key)` and returns its frame bytes.
fn valid_frame(build: &PackBuildIdentity, key: PackGroupKey) -> Vec<u8> {
    let programs = sample_programs();
    fixtures::frame_codec(fake::shared_catalog(Off), fake::snapshots_for(Off), Off)
        .encode_pack(build, key, &programs)
        .expect("refusal-free programs encode")
        .0
}

/// The rows of this adapter's cases: valid packs and corrupted or mismatched wire inputs.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("valid_pack_round_trips"),
        word: Word::Succeeds,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            Input {
                bytes: valid_frame(&build, key),
                build,
                key,
            }
        },
        expect: Expect::Value(DecodedPackSummary {
            symbol_count: 59_u64,
            absent_raw: 57_u32,
        }),
    },
    Case {
        name: CaseName("too_short_frame_refused"),
        word: Word::Refuses,
        input: || Input {
            bytes: vec![0_u8; 16],
            build: PackBuildIdentity::from("build-alpha"),
            key: PackGroupKey([7_u8; 32]),
        },
        expect: Expect::Error(PackFrameFault::TooShort),
    },
    Case {
        name: CaseName("corrupted_checksum_refused"),
        word: Word::Refuses,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            let mut bytes = valid_frame(&build, key);
            if let Some(last) = bytes.last_mut() {
                *last ^= 0xFF_u8;
            }
            Input { bytes, build, key }
        },
        expect: Expect::Error(PackFrameFault::ChecksumMismatch),
    },
    Case {
        name: CaseName("wrong_magic_header_refused"),
        word: Word::Refuses,
        input: || Input {
            bytes: frame_body(b"NOPE\x01rest"),
            build: PackBuildIdentity::from("build-alpha"),
            key: PackGroupKey([7_u8; 32]),
        },
        expect: Expect::Error(PackFrameFault::InvalidHeader),
    },
    Case {
        name: CaseName("truncated_header_refused"),
        word: Word::Refuses,
        input: || Input {
            bytes: frame_body(&PACK_FILE_HEADER),
            build: PackBuildIdentity::from("build-alpha"),
            key: PackGroupKey([7_u8; 32]),
        },
        expect: Expect::Error(PackFrameFault::Truncated),
    },
    Case {
        name: CaseName("invalid_utf8_build_refused"),
        word: Word::Refuses,
        input: || {
            let mut body = PACK_FILE_HEADER.to_vec();
            body.extend_from_slice(&2_u64.to_le_bytes());
            body.extend_from_slice(&[0xFF_u8, 0xFE_u8]);
            Input {
                bytes: frame_body(&body),
                build: PackBuildIdentity::from("build-alpha"),
                key: PackGroupKey([7_u8; 32]),
            }
        },
        expect: Expect::Error(PackFrameFault::InvalidUtf8),
    },
    Case {
        name: CaseName("mismatched_build_identity_refused"),
        word: Word::Refuses,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            Input {
                bytes: valid_frame(&build, key),
                build: PackBuildIdentity::from("build-beta"),
                key,
            }
        },
        expect: Expect::Error(PackFrameFault::BuildMismatch),
    },
    Case {
        name: CaseName("mismatched_group_key_refused"),
        word: Word::Refuses,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            Input {
                bytes: valid_frame(&build, key),
                build,
                key: PackGroupKey([9_u8; 32]),
            }
        },
        expect: Expect::Error(PackFrameFault::KeyMismatch),
    },
    Case {
        name: CaseName("trailing_bytes_after_payload_refused"),
        word: Word::Refuses,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            let frame = valid_frame(&build, key);
            let mut body = frame[32..].to_vec();
            body.push(0xAA_u8);
            Input {
                bytes: frame_body(&body),
                build,
                key,
            }
        },
        expect: Expect::Error(PackFrameFault::InvalidPayload),
    },
    Case {
        name: CaseName("corrupt_postcard_payload_refused"),
        word: Word::Refuses,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            let mut body = PACK_FILE_HEADER.to_vec();
            let build_bytes = build.as_ref().as_bytes();
            let build_len = u64::try_from(build_bytes.len()).expect("build len fits u64");
            body.extend_from_slice(&build_len.to_le_bytes());
            body.extend_from_slice(build_bytes);
            body.extend_from_slice(&key.0);
            body.extend_from_slice(&[0xFF_u8, 0xFF_u8]);
            Input {
                bytes: frame_body(&body),
                build,
                key,
            }
        },
        expect: Expect::Error(PackFrameFault::InvalidPayload),
    },
];

/// Runs `decode_pack` on one case input and projects its summary.
fn subject(input: Input) -> Result<Value, Failure> {
    let SchemaCaseInput { bytes, build, key } = input;
    let programs = fixtures::frame_codec(fake::shared_catalog(Off), fake::snapshots_for(Off), Off)
        .decode_pack(EncodedPack(bytes), &build, key)?;
    Ok(DecodedPackSummary {
        symbol_count: u64::from(TextCount::from(ProgramSymbolsView::from(&programs).0)),
        absent_raw: u32::from(ProgramAbsentWordView::from(&programs).0),
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
