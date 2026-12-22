//! Spelling-coverage and embedded-segment canonicalization contract tests (`tests.tsv:79-82`).
use crate::author_fixture;
use crate::recorder::PointLog;
use crate::subject::author::concepts::symbol_table::types::Symbols;
use crate::subject::author::types::{ByteSlice, SourcePath};
use crate::subject::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::subject::connection::concepts::fillers::interface::FillersServicePort as _;
use crate::subject::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use crate::subject::connection::concepts::typed_reader::types::NumberedFile;
use crate::subject::connection::types::{
    FieldRequest, FillDemand, LanguageNaming, NoteRequest, VisitRequest, WalkRequest, WordRequest,
};
use crate::subject::walk::concepts::numbered::interface::NumberedServicePort as _;
use crate::visit_fixture::Bound;
use crate::walk_fixture::FixtureWalk;
use instrumentation::Off;
use ryo_language::connection::concepts::typed_reader::interface::ConsumeServicePort;
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort as _;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{CellKind, NameText, Position};
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::{Element, FileSummary};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeSet, HashMap};

/// Consumer collecting kind names observed with non-empty token words.
struct WordCollector<'v> {
    /// Vocabulary kind names indexed by `KindBits`.
    kinds: &'v [NameText<'static>],
    /// Kind names observed with a non-`NO_SYMBOL` word.
    observed: BTreeSet<String>,
}

impl NumberedConsumer for WordCollector<'_> {
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<F: FactSource> ConsumeServicePort for Bound<'_, WordCollector<'_>, F> {
    fn consume(self, file: NumberedFile<'_>, _symbols: &mut Symbols) {
        let Bound(receiver, _) = self;
        for pos in 0..usize::from(FileSummary::from(file.tree).elements) {
            let at = Position::from(u32::try_from(pos).expect("pos fits u32"));
            let kind = usize::from(u16::from(Element::from((file.tree, at)).kind));
            if file
                .words
                .get(pos)
                .is_some_and(|&word| word != Symbol::NO_SYMBOL)
                && let Some(name) = receiver.kinds.get(kind)
            {
                let _inserted = receiver.observed.insert(<&str>::from(*name).to_owned());
            }
        }
    }
}

/// Walks `samples` through `FixtureWalk` and returns `(declared_carries_kinds, observed_with_text_kinds)`.
fn observe_spelling_coverage(samples: &[(&str, &[u8])]) -> (BTreeSet<String>, BTreeSet<String>) {
    let kit = PointLog::default();
    let factory = FixtureWalk::factory(kit.clone(), crate::fixture_symbols::new(kit.clone()));
    let provider = factory.worker();
    let vocab = provider.vocabulary();
    let spelled: BTreeSet<String> = vocab
        .kinds
        .0
        .iter()
        .enumerate()
        .filter_map(|(idx, name)| {
            let code = u16::try_from(idx).expect("kind fits u16");
            (provider.spells(KindBits::from(code)) == TextCarriage::Carries)
                .then(|| <&str>::from(*name).to_owned())
        })
        .collect();

    let walk = crate::numbering::new(
        factory,
        crate::fixture_symbols::new(kit.clone()),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::fixture_trees::new(kit.clone()),
        crate::visit_fixture::cells(),
    )
    .expect("links");
    let mut reader = walk.open_typed();
    let mut symbols = Symbols::default();
    let mut collector = WordCollector {
        kinds: &vocab.kinds.0,
        observed: BTreeSet::new(),
    };
    for (idx, &(path, bytes)) in samples.iter().enumerate() {
        let req = WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(u32::try_from(idx + 1_usize).expect("file id fits u32")),
            source: ByteSlice::from(bytes),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        };
        crate::visit_fixture::visit(
            &mut reader,
            VisitRequest {
                request: req,
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Wanted,
            },
            &mut symbols,
            &mut collector,
        )
        .expect("walk succeeds");
    }
    (spelled, collector.observed)
}

/// Checks spelling coverage, rejecting missing declared spellings (even with waivers) and stale or reasonless entries.
fn spelling_coverage_failures(
    spelled: &BTreeSet<String>,
    observed: &BTreeSet<String>,
    waivers: &str,
) -> Vec<String> {
    let mut failures = Vec::new();
    for line in waivers
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
    {
        match line.split_once('\t') {
            Some((kind, reason)) if !reason.trim().is_empty() => {
                let trimmed = kind.trim();
                match (spelled.contains(trimmed), observed.contains(trimmed)) {
                    (false, _) => failures.push(format!("stale waiver `{trimmed}`: not spelled")),
                    (true, true) => {
                        failures.push(format!("stale waiver `{trimmed}`: already covered"));
                    }
                    (true, false) => {}
                }
            }
            _ => failures.push(format!("waiver `{line}` has no reason")),
        }
    }
    for kind in spelled {
        if !observed.contains(kind) {
            failures.push(format!("spelled kind `{kind}` never observed with text"));
        }
    }
    failures
}

/// Hashes a canonical node key `(start, end, kind)` with SHA-256 into a stable 32-bit identifier.
fn key_hash(key: (u32, u32, u16)) -> u64 {
    let mut hasher = Sha256::new();
    hasher.update(key.0.to_le_bytes());
    hasher.update(key.1.to_le_bytes());
    hasher.update(key.2.to_le_bytes());
    let digest = hasher.finalize();
    let head: [u8; 4] = digest
        .as_slice()
        .get(0..4_usize)
        .expect("sha256 has 32 bytes")
        .try_into()
        .expect("4-byte prefix");
    u64::from(u32::from_le_bytes(head))
}

/// Canonicalizes `Relation::ExpressionShape` node and representative columns by least key per class.
fn canonicalize_expression_shapes(rows: &mut [[u64; 4]], key_of: impl Fn(u32) -> (u32, u32, u16)) {
    let catalog = crate::fixture_terms::catalog(Off);
    let kinds: Vec<CellKind> = catalog
        .columns(Relation::ExpressionShape)
        .iter()
        .map(|&col| catalog.kind(col))
        .collect();
    assert_eq!(
        kinds,
        [
            CellKind::Node,
            CellKind::Node,
            CellKind::File,
            CellKind::Span
        ],
        "ExpressionShape schema matches expected columns",
    );
    let pos = |bits: u64| u32::try_from(bits & 0xffff_ffff).unwrap_or(u32::MAX);
    let mut least: HashMap<u32, (u32, u32, u16)> = HashMap::new();
    for row in rows.iter() {
        let key = key_of(pos(row[0]));
        let _entry = least
            .entry(pos(row[1]))
            .and_modify(|held| *held = (*held).min(key))
            .or_insert(key);
    }
    for row in rows.iter_mut() {
        row[0] = key_hash(key_of(pos(row[0])));
        let rep = pos(row[1]);
        let rep_key = least.get(&rep).copied().unwrap_or_else(|| key_of(rep));
        row[1] = key_hash(rep_key);
    }
}

#[test]
fn a_spelled_kind_without_text_must_be_listed_with_a_reason() {
    let (spelled, observed) = observe_spelling_coverage(&[("empty.fx", b"")]);
    assert!(spelled.contains("word") && observed.is_empty());
    assert_eq!(
        spelling_coverage_failures(&spelled, &observed, "").len(),
        1_usize,
        "unobserved spelling fails",
    );
    assert_eq!(
        spelling_coverage_failures(&spelled, &observed, "word\tno source writes it").len(),
        1_usize,
        "missing declared spelling fails coverage even with a waiver list",
    );
    assert_eq!(
        spelling_coverage_failures(&spelled, &observed, "word\t").len(),
        2_usize,
        "reasonless waiver is refused and missing spelling still fails",
    );
}

#[test]
fn a_stale_entry_is_refused() {
    let (spelled, observed) = observe_spelling_coverage(&[("ok.fx", b"hello")]);
    assert!(
        spelling_coverage_failures(&spelled, &observed, "").is_empty(),
        "Carries kinds covered; Omitted kinds need no spelling",
    );
    assert_eq!(
        spelling_coverage_failures(&spelled, &observed, "word\tonce unreachable").len(),
        1_usize,
        "covered kind listed in waivers is refused as stale",
    );
    assert_eq!(
        spelling_coverage_failures(&spelled, &observed, "root\tnot spelled").len(),
        1_usize,
        "omitted kind listed in waivers is refused as stale",
    );
}

#[test]
fn two_numberings_of_the_same_embedded_segments_give_the_same_rows() {
    let key_a = |at: u32| match at {
        10 => (100_u32, 110_u32, 7_u16),
        11 => (200_u32, 210_u32, 7_u16),
        _ => (300_u32, 310_u32, 7_u16),
    };
    let key_b = |at: u32| match at {
        12 => (100_u32, 110_u32, 7_u16),
        10 => (200_u32, 210_u32, 7_u16),
        _ => (300_u32, 310_u32, 7_u16),
    };
    let mut rows_a = [[10, 11, 0, 0], [11, 11, 0, 0], [12, 11, 0, 0]];
    let mut rows_b = [[12, 10, 0, 0], [10, 10, 0, 0], [11, 10, 0, 0]];
    canonicalize_expression_shapes(&mut rows_a, key_a);
    canonicalize_expression_shapes(&mut rows_b, key_b);
    rows_a.sort_unstable();
    rows_b.sort_unstable();
    assert_eq!(
        rows_a, rows_b,
        "representative is the least member key regardless of numbering",
    );
}

#[test]
fn two_classes_stay_apart() {
    let mut rows = [[1, 1, 0, 0], [2, 1, 0, 0], [3, 3, 0, 0]];
    canonicalize_expression_shapes(&mut rows, |at| (at * 10_u32, at * 10_u32 + 5_u32, 7_u16));
    assert_eq!(
        rows[0][1], rows[1][1],
        "same-class members share representative"
    );
    assert_ne!(rows[0][1], rows[2][1], "distinct classes stay apart");
}
