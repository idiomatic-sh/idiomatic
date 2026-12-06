use ryo_language::inbound::use_cases::walk::interface::WalkUseCase;
use ryo_language::{
    FixedNamesError, Instruments, LanguageBuild, LanguageConnection, LanguageName, LanguageRegistration,
    NumberedWalk, OutcomeName, PointName, ProjectEngine, MeasurementCount,
};

/// Supply the caller's kit so each provider can construct its walk and project.
#[derive(Clone, Copy)]
struct QuietKit;
impl Instruments for QuietKit {
    type Start = ();
    fn enter(&self, _: PointName) {}
    fn leave(&self, _: (), _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// The registrar returns the provider's name and build to the caller.
type Receipt = (LanguageName, LanguageBuild);

/// Accept the concrete walk and project passed by the provider at registration.
struct LocalRegistrar;
impl LanguageRegistration for LocalRegistrar {
    type Registered = Receipt;
    fn register<W: WalkUseCase, I: Instruments, P: ProjectEngine + 'static>(
        &mut self, name: LanguageName, build: LanguageBuild, _: NumberedWalk<W, I>, _: P,
    ) -> Receipt {
        (name, build)
    }
}

/// Emit the common link probe and the Python-only probes in their respective provider targets.
macro_rules! python_fixture_probes {
    (linked) => {
        /// Compose the provider's default connection with the local kit (2a207464c python/src/lib.rs:56).
        pub fn linked_provider() -> Result<LanguageConnection, FixedNamesError> {
            lang::linked(QuietKit)
        }
    };
    () => {
        /// Select Python 3.10 at module scope for both configured entry points.
        pub const PY310: lang::settings::types::PythonTargetVersion = lang::settings::types::PythonTargetVersion::Py310;

        /// Build provider settings in a const context so configured callers can select a target before linking.
        pub const fn settings() -> lang::settings::parser_settings::value::PythonParserSettings {
            lang::settings::parser_settings::value::PythonParserSettings::new(PY310)
        }

        /// Compose both configured factories with the same settings (2a207464c python/src/fixtures/walking.rs:354).
        pub fn configured_provider() -> Result<(LanguageConnection, Receipt), FixedNamesError> {
            Ok((lang::linked_with_settings(settings(), QuietKit)?,
                lang::register_with_settings(settings(), QuietKit, &mut LocalRegistrar)?))
        }

        /// Convert each public Python point through the provider's From implementation.
        pub fn python_points() -> [PointName; 5] {
            use lang::PythonPoint::{ProjectContext, ProjectManifest, WalkFinished, WalkModel, WalkSyntax};
            [WalkSyntax, WalkFinished, WalkModel, ProjectManifest, ProjectContext].map(PointName::from)
        }
    };
}
python_fixture_probes!(linked);

/// Emit the common registration probe and the Rust and TypeScript point probes in their provider targets.
macro_rules! project_fixture_probe {
    (register) => {
        /// Compose the provider's registration entry with a local registrar (2a207464c python/src/lib.rs:56).
        pub fn registered_provider() -> Result<Receipt, FixedNamesError> {
            lang::register(QuietKit, &mut LocalRegistrar)
        }
    };
    (project) => {
        /// Convert each public Rust point through the provider's From implementation.
        pub fn rust_points() -> [PointName; 4] {
            use lang::RustPoint::{ProjectSpread, WalkFinished, WalkSyntax, WalkTree};
            [WalkSyntax, WalkFinished, WalkTree, ProjectSpread].map(PointName::from)
        }
    };
    (npm) => {
        /// Convert each public TypeScript point through the provider's From implementation.
        pub fn typescript_points() -> [PointName; 3] {
            use lang::TypescriptPoint::{WalkFinished, WalkRecognize, WalkSyntax};
            [WalkSyntax, WalkFinished, WalkRecognize].map(PointName::from)
        }
    };
}
project_fixture_probe!(register);
