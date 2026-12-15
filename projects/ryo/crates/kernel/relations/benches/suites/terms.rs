//! Classify real ordinary symbol IDs recorded during the same file scan.
use super::catalog::lines;
use super::catalog::{check_length, verdict};
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::{
    TermsService,
    terms::interface::{Terms as _, TermsServicePort},
    terms::types::{Symbol, SymbolMeaning},
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Replay workload for terms.
pub(crate) struct TermsReplay;
/// Prepared workload and output storage for one measured sample.
pub(crate) struct Input {
    /// Inputs decoded once, before timing.
    inputs: Vec<Symbol>,
    /// Preallocated storage for observed answers.
    answers: Vec<SymbolMeaning>,
}
impl<I: Instruments> ReplayCase<I> for TermsReplay {
    const OPERATION: OperationId = OperationId::new("relations.terms");
    type Prepared = Input;
    type Expected = Vec<String>;
    type Output<'a> = &'a [SymbolMeaning];
    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = lines(capture, "symbols.capture")?
            .map(|line| {
                line.parse::<u32>()
                    .map(Symbol::from)
                    .map_err(|error| ReplayError::new(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        check_length(capture, <Self as ReplayCase<I>>::OPERATION, inputs.len())?;
        let expected = lines(capture, "symbol-meanings.capture")?
            .map(str::to_owned)
            .collect::<Vec<_>>();
        check_length(capture, <Self as ReplayCase<I>>::OPERATION, expected.len())?;
        let answers = Vec::with_capacity(inputs.len());
        Ok(Preparation {
            prepared: Input { inputs, answers },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        for &input in &state.inputs {
            state.answers.push(TermsService.symbol_meaning(input));
        }
        &state.answers
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verdict(
            checks,
            "ordinary-symbol-meanings",
            actual
                .iter()
                .map(|meaning| match meaning {
                    SymbolMeaning::Name => "Name",
                    SymbolMeaning::Unassigned => "Unassigned",
                    SymbolMeaning::Unknown(_) => "Unknown",
                    SymbolMeaning::Word(_) => "Word",
                })
                .eq(expected.iter().map(String::as_str)),
        );
    }
}

use ryo_relations::terms::types::{
    AbsenceCause, DeclarationKind, DependencyKind, DependencyOrigin, MappingKind, ParameterKind,
    ValueKind, WordBlock,
};
use strum::IntoEnumIterator as _;

/// Price one `TermsServicePort::words_of` per logical input.
pub(crate) fn terms_words_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let reader = ryo_relations::factory::new(instrumentation::Off).terms();
    let inputs = [
        WordBlock::Declaration,
        WordBlock::Parameter,
        WordBlock::Value,
        WordBlock::Mapping,
        WordBlock::Origin,
        WordBlock::Dependency,
        WordBlock::Unknown,
    ];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(reader.words_of(*input));
        }
    });
}
/// Price one `TermsServicePort::owner_of` per logical input.
pub(crate) fn terms_owner_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let reader = ryo_relations::factory::new(instrumentation::Off).terms();
    let inputs = [
        WordBlock::Declaration,
        WordBlock::Parameter,
        WordBlock::Value,
        WordBlock::Mapping,
        WordBlock::Origin,
        WordBlock::Dependency,
        WordBlock::Unknown,
    ];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(reader.owner_of(*input));
        }
    });
}
/// Every declared word and the ordinary, unknown and unassigned classifications.
fn meaning_inputs() -> Vec<Symbol> {
    TermsService
        .declared_terms()
        .map(|term| term.symbol)
        .chain([7_u32.into(), 0xffff_05ff_u32.into(), 0xffff_07ff_u32.into()])
        .collect()
}
/// Price one `Terms::symbol_meaning` per logical input.
pub(crate) fn terms_symbol_meaning(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = meaning_inputs();
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(TermsService.symbol_meaning(*input));
        }
    });
}
/// Price one `Terms::is_term` per logical input.
pub(crate) fn terms_is_term(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = meaning_inputs();
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(TermsService.is_term(*input));
        }
    });
}
/// Price one `Terms::unknown_symbol` per logical input.
pub(crate) fn terms_unknown_symbol(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = (u8::MIN..=u8::MAX).map(Into::into).collect::<Vec<_>>();
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(TermsService.unknown_symbol(*input));
        }
    });
}
/// Price one `Terms::term_symbol` per logical input.
pub(crate) fn terms_term_symbol(bencher: divan::Bencher<'_, '_>, size: u32) {
    #[derive(Clone, Copy)]
    enum ClosedTerm {
        Declaration(DeclarationKind),
        Dependency(DependencyKind),
        Origin(DependencyOrigin),
        Mapping(MappingKind),
        Parameter(ParameterKind),
        Value(ValueKind),
    }
    let inputs = DeclarationKind::iter()
        .map(ClosedTerm::Declaration)
        .chain(DependencyKind::iter().map(ClosedTerm::Dependency))
        .chain(DependencyOrigin::iter().map(ClosedTerm::Origin))
        .chain(MappingKind::iter().map(ClosedTerm::Mapping))
        .chain(ParameterKind::iter().map(ClosedTerm::Parameter))
        .chain(ValueKind::iter().map(ClosedTerm::Value))
        .collect::<Vec<_>>();
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let symbol = match *input {
                ClosedTerm::Declaration(word) => TermsService.term_symbol(word),
                ClosedTerm::Dependency(word) => TermsService.term_symbol(word),
                ClosedTerm::Origin(word) => TermsService.term_symbol(word),
                ClosedTerm::Mapping(word) => TermsService.term_symbol(word),
                ClosedTerm::Parameter(word) => TermsService.term_symbol(word),
                ClosedTerm::Value(word) => TermsService.term_symbol(word),
            };
            let _answer = std::hint::black_box(symbol);
        }
    });
}
/// Price one `Terms::reason_name` per logical input.
pub(crate) fn terms_reason_name(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [
        AbsenceCause::NoSuchConstruct,
        AbsenceCause::NotCode,
        AbsenceCause::NotAKeyedDocument,
        AbsenceCause::NotADocument,
        AbsenceCause::NotYetRead,
        AbsenceCause::NoManifests,
    ];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(TermsService.reason_name(*input));
        }
    });
}
/// Price one `Terms::declared_terms` per logical input.
pub(crate) fn terms_declared_terms(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [()];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let _input = std::hint::black_box(input);
            let _answer = std::hint::black_box({
                TermsService
                    .declared_terms()
                    .map(std::hint::black_box)
                    .count()
            });
        }
    });
}

use ryo_replay::RecordingKit;

/// Bound worker and the selected block.
type BlockInput<W> = (W, WordBlock);

/// Resolve a requested closed block using its pinned ordinal spellings.
fn vocabulary<W>(
    capture: &Capture,
    kit: W,
    index: usize,
) -> Result<Preparation<BlockInput<W>, Vec<String>>, ReplayError> {
    let block = match lines(capture, "input.capture")?.nth(index) {
        Some("declaration") => WordBlock::Declaration,
        Some("parameter") => WordBlock::Parameter,
        Some("value") => WordBlock::Value,
        Some("mapping") => WordBlock::Mapping,
        Some("dependency") => WordBlock::Dependency,
        Some("origin") => WordBlock::Origin,

        _ => return Err(ReplayError::new("missing vocabulary block")),
    };
    let expected = lines(capture, "expected.capture")?
        .nth(index)
        .ok_or_else(|| ReplayError::new("missing reference words"))?
        .split_ascii_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if expected.is_empty() {
        return Err(ReplayError::new("empty reference block"));
    }
    Ok(Preparation {
        prepared: (kit, block),
        expected,
    })
}

/// Select a single measured owner through the production vocabulary reader.
macro_rules! projection {
    ($name:ident,$point:literal,$index:literal) => {
        #[doc=concat!("Check the complete ordinal projection for ",$point,".")]
        pub(crate) struct $name;
        impl $name {
            /// Select exactly the production point priced by this replay.
            pub(crate) const POINT: &'static str = $point;
        }
        impl<W: TermsServicePort + 'static> ReplayCase<RecordingKit, W> for $name {
            const OPERATION: OperationId = OperationId::new(Self::POINT);
            type Prepared = BlockInput<W>;
            type Expected = Vec<String>;
            type Output<'a> = Vec<ryo_table::table::types::NameText<'static>>;
            fn prepare(
                capture: &Capture,
                kit: W,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                check_length(capture, <Self as ReplayCase<RecordingKit, W>>::OPERATION, 1)?;
                vocabulary(capture, kit, $index)
            }
            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                state.0.words_of(state.1)
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                verdict(checks, "block-size", actual.len() == expected.len());
                verdict(
                    checks,
                    "ordinal-spellings",
                    actual
                        .into_iter()
                        .map(<&str>::from)
                        .eq(expected.iter().map(String::as_str)),
                );
            }
        }
    };
}
projection!(DispatchReplay, "relations.terms.words", 0);
projection!(DeclarationReplay, "relations.words.declaration", 0);
projection!(ParameterReplay, "relations.words.parameter", 1);
projection!(ValueReplay, "relations.words.value", 2);
projection!(MappingReplay, "relations.words.mapping", 3);
projection!(DependencyReplay, "relations.words.dependency", 4);
projection!(OriginReplay, "relations.words.origin", 5);
