//! Deterministic laziness and bounded-storage telemetry probe test for `sqlparser_tree`.

use super::constants::{SOFT_CAP_LEXEMES, SOFT_CAP_LINES, SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES};
use super::types::{LineStart, SqlLexeme, SqlNodeRecord, SqlStorage};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::syntax_tree_provider::contract::{
    ProviderContractSpec, ProviderTelemetryProbe, StorageTelemetry,
    check_provider_invariants_with_probe,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{
    ByteSpan, Instruments, MeasurementCount, NameText, OutcomeName, PointName, SyntaxAcceptance,
};
use std::sync::Arc;

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "scope")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct SqlAdapterProvider<P>(P);

struct SqlProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a SqlAdapterProvider<P>, &'a mut C, &'a mut P::Storage)> for SqlProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a SqlAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for SqlProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for SqlAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("script"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SqlProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct SqlStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<SqlStorage> for SqlStorageProbe {
    fn sample(&self, storage: &SqlStorage) -> StorageTelemetry {
        let retained_bytes = storage
            .nodes
            .capacity()
            .saturating_mul(size_of::<SqlNodeRecord>())
            .saturating_add(
                storage
                    .lexemes
                    .capacity()
                    .saturating_mul(size_of::<SqlLexeme>()),
            )
            .saturating_add(storage.decoded_text.0.capacity())
            .saturating_add(
                storage
                    .line_index
                    .lines
                    .capacity()
                    .saturating_mul(size_of::<LineStart>()),
            )
            .saturating_add(
                storage
                    .line_index
                    .utf8_col_bytes
                    .capacity()
                    .saturating_mul(size_of::<u32>()),
            )
            .saturating_add(
                storage
                    .diagnostics
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
            );
        StorageTelemetry {
            retained_bytes,
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
}

#[test]
fn sql_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let adapter = super::adapter::SyntaxTreeSqlparserTreeAdapter::new(
        kit,
        |scope_kit: LazyCountingKit, root_span: ByteSpan| {
            lexical_scope_factory::new(scope_kit, root_span)
        },
    );
    let provider = SqlAdapterProvider(adapter);
    let cap_bytes = SOFT_CAP_NODES
        .saturating_mul(size_of::<SqlNodeRecord>())
        .saturating_add(SOFT_CAP_LEXEMES.saturating_mul(size_of::<SqlLexeme>()))
        .saturating_add(SOFT_CAP_TEXT_BYTES)
        .saturating_add(SOFT_CAP_LINES.saturating_mul(size_of::<LineStart>()))
        .saturating_add(SOFT_CAP_TEXT_BYTES.saturating_mul(size_of::<u32>()))
        .saturating_add(64_usize.saturating_mul(size_of::<ByteSpan>()));
    let probe = SqlStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "query.sql",
            tiny: "SELECT 1;\n",
            prefix: "",
            unit: "-- note\nSELECT id, name FROM users WHERE active = 1;\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
}
