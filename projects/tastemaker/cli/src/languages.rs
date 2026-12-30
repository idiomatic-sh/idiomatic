//! The languages this build links, one for each enabled feature: the edge is the one place that names them, and hands
//! them to the analysis port's factory.

use ryo::query::LanguageBundle as _;
use ryo::query::{LanguageRegistrations, RegistrationError};
use tastemaker_values::domain::files::types::{Declarer, DirectoryName, SkippedDirectory};

/// A user cannot change the providers selected at build time.
impl crate::outcome::remedy::Remedy for RegistrationError {
    fn next(&self) -> crate::outcome::remedy::Next {
        crate::outcome::remedy::Next::Report
    }
}

/// Registers every enabled built-in language provider on a fresh SDK registration bundle.
pub(crate) fn linked() -> Result<impl ryo::query::LanguageBundle, RegistrationError> {
    let regs = Ok::<_, RegistrationError>(LanguageRegistrations::new());
    #[cfg(feature = "css")]
    let regs = regs?
        .with_provider(|w| ryo::connect_provider!(target_roles, w, ryo_css::factory::new))
        .map(|(regs, _)| regs);
    #[cfg(feature = "go")]
    let regs = regs?
        .with_provider(|w| ryo::connect_provider!(terms_roles, w, ryo_go::factory::new))
        .map(|(regs, _)| regs);
    #[cfg(feature = "html")]
    let regs = regs?
        .with_provider(|w| ryo::connect_provider!(base_roles, w, ryo_html::factory::new))
        .map(|(regs, _)| regs);
    #[cfg(feature = "json")]
    let regs = regs?
        .with_provider(|w| ryo::connect_provider!(decoded_roles, w, ryo_json::factory::new))
        .map(|(regs, _)| regs);
    #[cfg(feature = "markdown")]
    let regs = regs?
        .with_provider(|w| ryo::connect_provider!(targets_roles, w, ryo_markdown::factory::new))
        .map(|(regs, _)| regs);
    #[cfg(feature = "python")]
    let regs = regs?
        .with_provider(|w| {
            ryo::connect_provider!(
                reader_roles,
                w,
                ryo_python::settings::Settings::default(),
                ryo_python::factory::new
            )
        })
        .map(|(regs, _)| regs);
    #[cfg(feature = "rust")]
    let regs = regs?
        .with_provider(|w| ryo::connect_provider!(expansion_roles, w, ryo_rust::factory::new))
        .map(|(regs, _)| regs);
    #[cfg(feature = "toml")]
    let regs = regs?
        .with_provider(|w| ryo::connect_provider!(text_roles, w, ryo_toml::factory::new))
        .map(|(regs, _)| regs);
    #[cfg(feature = "typescript")]
    let regs = regs?
        .with_provider(|w| ryo::connect_provider!(flow_roles, w, ryo_typescript::factory::new))
        .map(|(regs, _)| regs);
    regs.map(LanguageRegistrations::into_bundle)
}

/// Keep the opaque bundle in the command that owns it. Repository discovery
/// and analysis must see exactly the same registrations.
pub(crate) fn for_command()
-> Result<(impl ryo::query::LanguageBundle, Vec<SkippedDirectory>), RegistrationError> {
    let bundle = linked()?;
    let skips = skipped_from(&bundle);
    Ok((bundle, skips))
}

/// The directories `languages` never read, each with the languages that declare it.
#[must_use]
fn skipped_from(languages: &impl ryo::query::LanguageBundle) -> Vec<SkippedDirectory> {
    languages
        .skipped()
        .0
        .into_iter()
        .map(|skip| SkippedDirectory {
            name: DirectoryName(skip.directory.as_ref().into()),
            by: skip
                .languages
                .into_iter()
                .map(|language| Declarer(language.as_ref().into()))
                .collect(),
        })
        .collect()
}

/// The directories the languages this build links never read, each with the languages that declare it: what every walk of the
/// repository skips beside `.gitignore`.
pub(crate) fn skipped() -> Result<Vec<SkippedDirectory>, RegistrationError> {
    Ok(skipped_from(&linked()?))
}

/// What `-V` says of the languages linked, each as `<language> <version>`, or that none is.
pub(crate) fn described() -> Result<String, RegistrationError> {
    let linked = linked()?.languages().0;
    if linked.is_empty() {
        return Ok("no language linked".to_owned());
    }
    Ok(linked
        .iter()
        .map(|language| format!("{} {}", language.name.as_ref(), language.build.as_ref()))
        .collect::<Vec<_>>()
        .join(", "))
}
