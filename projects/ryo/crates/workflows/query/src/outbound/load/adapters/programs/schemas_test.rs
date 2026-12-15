//! What the schemas of this adapter accept and refuse, one row of `CASES` for each input.

use super::super::concepts::frame_codec::service::{FrameCodec as _, FrameCodecService};
use super::super::constants::PACK_FILE_HEADER;
use super::super::types::PackFrameFault;
use super::super::types::{EncodedPack, PackGroupKey};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::load::factory::PackFormat;
use crate::outbound::load::types::PackBuildIdentity;
use instrumentation::Off;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    ExpansionService, KindCheckService, LowerEnv, LowerParts, LowerService, TypingService,
    lower::types::{RuleId, RuleRole, WrittenText},
};
use ryo_programs::ProgramSnapshots as _;
use ryo_programs::{
    LinkedLanguage, Load as _, LoadEnv, LoadRequest, LoadService, PackSource, Programs,
    RelationSupply, RuleSource, Supply,
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    catalog::types::Relation,
    description::types::{KindVocabulary, KindWord, LanguageName},
};
use ryo_ryoql::ryo_ql_syntax::service::query_module_catalog_try_new;
use ryo_ryoql::{ParseService, QueryText, RuleText, RyoQlSyntaxEnv, RyoQlSyntaxService};

/// Concrete test `RyoQlSyntaxEnv` and `LowerEnv` for schema round-trip proofs.
struct SchemaTestEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
}

impl RyoQlSyntaxEnv for SchemaTestEnv {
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

impl LowerEnv for SchemaTestEnv {
    type Expand = ExpansionService<
        CatalogService,
        OperatorCatalogService<Off>,
        ArgumentsService<Off>,
        OperatorsService<
            ArgumentsService<Off>,
            ParsersService<ArgumentsService<Off>, Off>,
            TextOpsService<ArgumentsService<Off>, ParsersService<ArgumentsService<Off>, Off>, Off>,
            Off,
        >,
        Off,
    >;
    type KindCheck = KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<Off>,
    >;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for SchemaTestEnv {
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

/// Concrete test `LoadEnv` for schema round-trip proofs.
struct SchemaLoadEnv<D>(std::marker::PhantomData<fn() -> D>);

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> LoadEnv
    for SchemaLoadEnv<D>
{
    type Dictionaries = D;
    type Parse = ParseService<RyoQlSyntaxService<SchemaTestEnv>, Off>;
    type Lower = LowerService<SchemaTestEnv>;
    type Prepare = PrepareService<KernelsService<CompareService<Off>, Off, D>, Off, D>;
    type Terms = TermsService;
    type Instruments = Off;
}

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
    let syntax = RyoQlSyntaxService::<SchemaTestEnv>::new(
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
    let parse = ParseService::new(syntax, Off);
    let compare = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let lower = ryo_plan::factory::new(LowerParts {
        sessions: SchemaTestEnv {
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
            ryo_plan::factory::QuerySessions(Off),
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
            ryo_symbols::factory::new(Off),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let loader = LoadService::<SchemaLoadEnv<_>>::new(
        parse,
        lower,
        prepare,
        TermsService,
        ryo_symbols::factory::new(Off),
        Off,
    );

    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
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
    FrameCodecService::new(
        crate::outbound::load::adapters::programs::types::PostcardEnvelope,
        PackFormat::new(CatalogService, Off).program_codec(),
        {
            let snapshots = ryo_programs::ProgramSnapshotService::new(
                crate::outbound::load::fixtures::snapshots::prepared_snapshots(Off),
                ryo_symbols::factory::new(Off),
                Off,
            );
            move |snapshot| snapshots.restore_programs(snapshot)
        },
        Off,
    )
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
    let programs = FrameCodecService::new(
        crate::outbound::load::adapters::programs::types::PostcardEnvelope,
        PackFormat::new(CatalogService, Off).program_codec(),
        {
            let snapshots = ryo_programs::ProgramSnapshotService::new(
                crate::outbound::load::fixtures::snapshots::prepared_snapshots(Off),
                ryo_symbols::factory::new(Off),
                Off,
            );
            move |snapshot| snapshots.restore_programs(snapshot)
        },
        Off,
    )
    .decode_pack(EncodedPack(bytes), &build, key)?;
    Ok(DecodedPackSummary {
        symbol_count: u64::from(ryo_symbols::lookup::types::TextCount::from(
            ryo_programs::symbols(&programs),
        )),
        absent_raw: u32::from(ryo_programs::absent_word(&programs)),
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
