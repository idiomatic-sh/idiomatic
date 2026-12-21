#![no_main]

use libfuzzer_sys::fuzz_target;
use ryo::query::LanguageRegistrations;
use ryo_language::FileSummary;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::{
    interface::{ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _},
    types::NumberedFile,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort as _,
};
use ryo_language::connection::types::{
    FieldRequest, FileCompleteness, LanguageNaming, NoteRequest, VisitRequest, WalkRequest,
    WordRequest,
};
use ryo_python::settings::Settings;

use std::ptr::NonNull;

struct Delivery {
    received: Option<NonNull<Symbols>>,
}

impl NumberedConsumerServicePort for Delivery {
    type Session<'a, F: FileFactsServicePort + 'a> = Receiver<'a>;
}

struct Receiver<'a>(&'a mut Delivery, FileCompleteness);

impl<'a, F: FileFactsServicePort> From<(&'a mut Delivery, &'a mut F)> for Receiver<'a> {
    fn from((delivery, facts): (&'a mut Delivery, &'a mut F)) -> Self {
        Self(delivery, facts.completeness())
    }
}

impl ConsumeServicePort for Receiver<'_> {
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        assert!(self.0.received.replace(NonNull::from(symbols)).is_none());
        assert_eq!(file.completeness, self.1);
        assert_eq!(
            file.words.len(),
            usize::from(FileSummary::from(file.tree).elements)
        );
    }
}

fn visit<R: NumberedReaderServicePort>(mut reader: R, source: ByteSlice<'_>) {
    let request = VisitRequest {
        request: WalkRequest {
            path: "input.py".into(),
            file: 0_u32.into(),
            source,
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    let mut delivery = Delivery { received: None };
    let mut symbols = Symbols::default();
    let result = R::Session::from((&mut reader, &mut delivery)).visit(request, &mut symbols);
    if result.is_ok() {
        assert_eq!(delivery.received, Some(NonNull::from(&symbols)));
    }
    reader.release_tree();
}

const MAX_FUZZ_BYTES: usize = 65_536;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_FUZZ_BYTES {
        return;
    }

    LanguageRegistrations::new()
        .with_provider(|wiring| {
            let worker = wiring.clone();
            let dependencies = wiring.clone();
            let project = wiring.project_service(
                move || dependencies.project_dependencies(),
                move |kit| worker.with_kit(kit).reader_roles(Settings::default()),
            );
            let provider = ryo_python::factory::new(
                project,
                wiring.dictionaries().clone(),
                wiring.cells(),
                wiring.catalog(),
                wiring.description(),
                &wiring.registrar(),
            )?;
            visit(provider.as_ref().walk.open(), data.into());
            Ok(provider)
        })
        .expect("register python provider");
});
