//! Each vocabulary declares its enum, spelling and wire ordinal together.

/// Emit a public word set with stable discriminants and language-neutral spelling.
macro_rules! vocabulary_type {
    ($(#[$doc:meta])* $kind:ident, $block:ident; $( $(#[$variant_doc:meta])* $variant:ident = $ordinal:literal ),+ $(,)?) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash,
            strum::IntoStaticStr, strum::EnumCount, strum::EnumIter)]
        #[strum(serialize_all = "kebab-case")]
        #[repr(u8)]
        pub enum $kind {
            $( $(#[$variant_doc])* $variant = $ordinal, )+
        }
    };
}

/// Supply the `DeclarationKind` schema to the enum and its codec.
macro_rules! declaration_kind_words {
    ($callback:ident) => {
        $callback! {
            /// What a declaration declares: the closed set of abstractions every language maps its own
            /// declaration kinds onto, keeping its own distinction in the row's refinement.
            DeclarationKind, Declaration;
                /// A free function.
                Function = 0,
                /// A function declared on a type.
                Method = 1,
                /// A class.
                Class = 2,
                /// A record type with named or positional fields.
                Struct = 3,
                /// An enumeration.
                Enum = 4,
                /// One member of an enumeration.
                EnumMember = 5,
                /// A contract of methods a type implements nominally.
                Trait = 6,
                /// A contract of members a type satisfies.
                Interface = 7,
                /// A named type that is none of the kinds above.
                Type = 8,
                /// Another name for an existing type.
                TypeAlias = 9,
                /// A type a declaration is generic over.
                TypeParameter = 10,
                /// A named group of declarations.
                Namespace = 11,
                /// The unit of code a source file declares itself part of.
                Package = 12,
                /// A name an import binds.
                Import = 13,
                /// A named value that may be assigned: a variable or a local binding.
                Variable = 14,
                /// A named value fixed where it is declared.
                Constant = 15,
                /// A name a callable binds to an argument or to a result.
                Parameter = 16,
                /// A data member declared on a type.
                Property = 17,
                /// A named rule that expands into code where it is invoked.
                Macro = 18,
                /// A titled part of a document; sections nest through the scope of the declaration. Code languages never write it.
                Section = 19,
                /// An anchor, an id or a label a document gives a place so that other places can name it. Code languages never write it.
                Label = 20,
                /// A block that implements a type, or a contract for a type, named by its header: an `impl` block. No other linked
                /// language has the construct: a class's members are declared in the class, and a contract it satisfies is `inherits`.
                Implementation = 21,
        }
    };
}

/// Supply the `DependencyKind` schema to the enum and its codec.
macro_rules! dependency_kind_words {
    ($callback:ident) => {
        $callback! {
            /// How a package depends on another.
            DependencyKind, Dependency;
                /// Needed to build and to run.
                Normal = 0,
                /// Needed to test.
                Dev = 1,
                /// Needed to build only.
                Build = 2,
                /// Expected of whoever uses the package.
                Peer = 3,
        }
    };
}

/// Supply the `DependencyOrigin` schema to the enum and its codec.
macro_rules! dependency_origin_words {
    ($callback:ident) => {
        $callback! {
            /// Where a dependency says the package it needs comes from, as its manifest writes it: how the package is found, not whether the
            /// repository holds it (the row's `target` says that). A requirement that names a package by a version range is `registry` even when a
            /// workspace member of that name answers it.
            DependencyOrigin, Origin;
                /// A package index, by the package's name and a version.
                Registry = 0,
                /// A directory, by its path.
                Path = 1,
                /// A git repository, by its URL.
                Git = 2,
                /// An archive, by its URL.
                Url = 3,
                /// A member of the manifest's own workspace, by its name.
                Workspace = 4,
        }
    };
}

/// Supply the `MappingKind` schema to the enum and its codec.
macro_rules! mapping_kind_words {
    ($callback:ident) => {
        $callback! {
            /// How a mapping of a data document is written.
            MappingKind, Mapping;
                /// Opened by its own header.
                Standard = 0,
                /// Never written, only implied by a longer header.
                Implicit = 1,
                /// Opened by a dotted key.
                Dotted = 2,
                /// Written inline as a value.
                Inline = 3,
                /// One member of a list of mappings.
                SequenceMember = 4,
        }
    };
}

/// Supply the `ParameterKind` schema to the enum and its codec.
macro_rules! parameter_kind_words {
    ($callback:ident) => {
        $callback! {
            /// How a parameter takes its argument.
            ParameterKind, Parameter;
                /// The value a method is called on.
                Receiver = 0,
                /// Passed by position only.
                Positional = 1,
                /// Passed by position or by name.
                PositionalOrKeyword = 2,
                /// Passed by name only.
                KeywordOnly = 3,
                /// Collects the remaining positional arguments.
                VariadicPositional = 4,
                /// Collects the remaining named arguments.
                VariadicKeyword = 5,
                /// A named result the callable returns.
                Result = 6,
        }
    };
}

/// Supply the `ValueKind` schema to the enum and its codec.
macro_rules! value_kind_words {
    ($callback:ident) => {
        $callback! {
            /// What a value of a data document is.
            ValueKind, Value;
                /// Text.
                String = 0,
                /// A whole number.
                Integer = 1,
                /// A number with a fraction.
                Float = 2,
                /// True or false.
                Boolean = 3,
                /// A date, a time, or both.
                Datetime = 4,
                /// An ordered list of values.
                Sequence = 5,
                /// A mapping written inline as a value.
                InlineMapping = 6,
                /// A mapping the key opens.
                Mapping = 7,
                /// A list of mappings the key opens.
                SequenceOfMappings = 8,
                /// An explicit null value in a format that represents it.
                Null = 9,
        }
    };
}
