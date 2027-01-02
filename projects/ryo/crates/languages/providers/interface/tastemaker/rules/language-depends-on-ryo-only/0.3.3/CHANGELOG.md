# 0.3.3

Allow `idiomatic-sh-ryo-operators` strictly in `[dev-dependencies]` for provider contract tests (exercising DIP-injected operator services like `LexicalScopeService` and `FlatTreeValidatorService`), while continuing to reject it in runtime `[dependencies]` and `[build-dependencies]`. Add the `operators-is-development-only` validation scenario.

# 0.3.2

Allow provider fixtures by package identity only in development dependencies. Reject runtime and build aliases.

# 0.3.1

Allow the verified replay runner in development dependencies.

# language-depends-on-ryo-only 0.3.0

A language depends on the language contract crate, `ryo_language` (package `idiomatic-sh-ryo-language`), in place of the SDK (`ryo`, package `idiomatic-sh-ryo-sdk`): the 29 Nov contracts move what a language implements and names out of the SDK into `outbound/language` (sheet `outbound/language`, `languages` IMPORTS: language). The key `ryo_language` is the one `ryo_*` key allowed; every other crate of ryo is still refused by key and by package. The scenario that depended on the engine names `idiomatic-sh-ryo-operators`, since the old private `language` crate is now the allowed contract crate. Everything else is as in 0.2.0.

It also reports the shared benchmark or its contract crate outside `[dev-dependencies]` (a normal or a build dependency), which 0.2.0's description states but its query never read: 0.2.0's scenarios `benchmark-runtime`, `benchmark-build` and `benchmark-contracts-development` do not hold under build 139's `tm` (validated 29 Nov); they hold here.
