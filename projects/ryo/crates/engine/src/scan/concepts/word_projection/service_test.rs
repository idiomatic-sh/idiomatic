//! Contract and unit tests for per-file grouping and field vocabulary refresh.
use super::interface::WordProjectionServicePort;
use crate::file_visit::types::{FileDemand, PreparedGroups};
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::screening_pass::types::FieldVocabulary;
use crate::scan::service_test;
use crate::scan::types::{
    EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead, ProjectNotes, ScanFile,
    SelectionNumber,
};
use instrumentation::Off;
use ryo_language::NameText;
use ryo_language::author::types::{RootPath, SourcePath};
use ryo_language::connection::types::LanguageNaming;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;

fn check(service: &impl WordProjectionServicePort) {
    let mut dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let mut fields = WordSlice::default();
    service.refresh_file_fields(&[], FieldVocabulary::PerFile, &mut dict, &mut fields);
    assert_eq!(fields.as_ref(), []);

    let dynamic = [NameText::from("name"), NameText::from("body")];
    service.refresh_file_fields(&dynamic, FieldVocabulary::PerFile, &mut dict, &mut fields);
    assert_eq!(fields.as_ref().len(), 2);

    let unchanged = fields.as_ref().to_vec();
    service.refresh_file_fields(&[], FieldVocabulary::Fixed, &mut dict, &mut fields);
    assert_eq!(fields.as_ref(), unchanged.as_slice());

    let root = RootPath::from("/repo".to_owned());
    let file = ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("empty.py"),
        read: FileRead::Available {
            bytes: FileBytes::from(&b""[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        executable: Ok(ExecutablePermission::NotExecutable),
        language: FileLanguage::Unclaimed,
        rules: EnabledRules {
            rules: &[],
            selection: SelectionNumber::from(0_u32),
        },
        naming: LanguageNaming::Detected,
        project: ProjectNotes::Unwanted,
        root: &root,
    };
    let grouped = service.group(
        &[],
        &PreparedGroups::default(),
        &file,
        &FileDemand::default(),
    );
    assert!(grouped.0.is_empty());
}

#[test]
fn contract_groups_entries_and_refreshes_dynamic_fields() {
    check(&super::factory::new(service_test::dictionaries(Off), Off));
}
