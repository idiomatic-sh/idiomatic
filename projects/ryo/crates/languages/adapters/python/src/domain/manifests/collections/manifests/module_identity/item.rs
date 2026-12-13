//! Emit only real requested file identities; unavailable root context is explicitly partial.
use crate::domain::{links::types::Linked, module_context::types::ModuleContexts};
use crate::types::{ManifestSymbols as _, PythonSemantics};
/// Project module identity reader.
pub(crate) struct ModuleIdentityItem;
ryo_language::reads! {
    ModuleIdentityItem => ryo_language::ModuleIdentity, manifests(Linked) |input, symbols|
    model contexts: ModuleContexts = (Some(input.derived.module_context.clone())) {
        each (contexts.partial.0.then_some(super::constants::INCOMPLETE)) as reason {
            partial reason => ryo_language::Missing::Any;
        }
        each (&contexts.rows) as module {
            row {
                file: value(module.file),
                path: value(ryo_language::SymbolTable::intern_derived(&PythonSemantics::TABLE, symbols, ryo_language::ByteSlice::from(&[][..]), ryo_language::NameText::from(module.path.0.as_ref()))),
                module_name: value(ryo_language::SymbolTable::intern_derived(&PythonSemantics::TABLE, symbols, ryo_language::ByteSlice::from(&[][..]), ryo_language::NameText::from(module.module_name.0.as_ref()))),
                package_name: value(ryo_language::SymbolTable::intern_derived(&PythonSemantics::TABLE, symbols, ryo_language::ByteSlice::from(&[][..]), ryo_language::NameText::from(module.package_name.0.as_ref()))),
                package_root_name: value(ryo_language::SymbolTable::intern_derived(&PythonSemantics::TABLE, symbols, ryo_language::ByteSlice::from(&[][..]), ryo_language::NameText::from(module.package_root_name.0.as_ref()))),
            }
        }
    }
}
