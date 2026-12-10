//! Source provenance labels shared by the reader and independently asserted fixtures.
/// The language builtin namespace supplies the name.
pub(crate) const BUILTIN: &str = crate::domain::syntax::constants::BUILTIN;
/// A local binding supplies a value without an imported path.
pub(crate) const LOCAL: &str = "local";
/// No lexical declaration supplies a known canonical path.
pub(crate) const UNRESOLVED: &str = "unresolved";
/// Namespace events prevent a unique lexical origin.
pub(crate) const AMBIGUOUS: &str = "ambiguous";
/// Canonical module prefix for Python builtin identities.
pub(crate) const BUILTIN_MODULE: &str = "builtins";
/// Why an incomplete syntax tree cannot supply complete provenance facts.
pub(crate) const INCOMPLETE: &str = "qualified names require a complete syntax tree";

use super::types::{Builtin, Version};
use ryo_language::NameText;
/// Version is inapplicable to non-builtin lexical provenance.
pub(crate) const NOT_APPLICABLE: Version = Version {
    major: ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
};
/// `CPython` 3.15.0rc2 builtin and default-site inventory, independently captured in standard fixtures.
pub(crate) const BUILTIN_NAMES: &[NameText<'static>] = &[
    ryo_language::name_literal(b"ArithmeticError"),
    ryo_language::name_literal(b"AssertionError"),
    ryo_language::name_literal(b"AttributeError"),
    ryo_language::name_literal(b"BaseException"),
    ryo_language::name_literal(b"BaseExceptionGroup"),
    ryo_language::name_literal(b"BlockingIOError"),
    ryo_language::name_literal(b"BrokenPipeError"),
    ryo_language::name_literal(b"BufferError"),
    ryo_language::name_literal(b"BytesWarning"),
    ryo_language::name_literal(b"ChildProcessError"),
    ryo_language::name_literal(b"ConnectionAbortedError"),
    ryo_language::name_literal(b"ConnectionError"),
    ryo_language::name_literal(b"ConnectionRefusedError"),
    ryo_language::name_literal(b"ConnectionResetError"),
    ryo_language::name_literal(b"DeprecationWarning"),
    ryo_language::name_literal(b"EOFError"),
    ryo_language::name_literal(b"Ellipsis"),
    ryo_language::name_literal(b"EncodingWarning"),
    ryo_language::name_literal(b"EnvironmentError"),
    ryo_language::name_literal(b"Exception"),
    ryo_language::name_literal(b"ExceptionGroup"),
    ryo_language::name_literal(b"False"),
    ryo_language::name_literal(b"FileExistsError"),
    ryo_language::name_literal(b"FileNotFoundError"),
    ryo_language::name_literal(b"FloatingPointError"),
    ryo_language::name_literal(b"FutureWarning"),
    ryo_language::name_literal(b"GeneratorExit"),
    ryo_language::name_literal(b"IOError"),
    ryo_language::name_literal(b"ImportCycleError"),
    ryo_language::name_literal(b"ImportError"),
    ryo_language::name_literal(b"ImportWarning"),
    ryo_language::name_literal(b"IndentationError"),
    ryo_language::name_literal(b"IndexError"),
    ryo_language::name_literal(b"InterruptedError"),
    ryo_language::name_literal(b"IsADirectoryError"),
    ryo_language::name_literal(b"KeyError"),
    ryo_language::name_literal(b"KeyboardInterrupt"),
    ryo_language::name_literal(b"LookupError"),
    ryo_language::name_literal(b"MemoryError"),
    ryo_language::name_literal(b"ModuleNotFoundError"),
    ryo_language::name_literal(b"NameError"),
    ryo_language::name_literal(b"None"),
    ryo_language::name_literal(b"NotADirectoryError"),
    ryo_language::name_literal(b"NotImplemented"),
    ryo_language::name_literal(b"NotImplementedError"),
    ryo_language::name_literal(b"OSError"),
    ryo_language::name_literal(b"OverflowError"),
    ryo_language::name_literal(b"PendingDeprecationWarning"),
    ryo_language::name_literal(b"PermissionError"),
    ryo_language::name_literal(b"ProcessLookupError"),
    ryo_language::name_literal(b"PythonFinalizationError"),
    ryo_language::name_literal(b"RecursionError"),
    ryo_language::name_literal(b"ReferenceError"),
    ryo_language::name_literal(b"ResourceWarning"),
    ryo_language::name_literal(b"RuntimeError"),
    ryo_language::name_literal(b"RuntimeWarning"),
    ryo_language::name_literal(b"StopAsyncIteration"),
    ryo_language::name_literal(b"StopIteration"),
    ryo_language::name_literal(b"SyntaxError"),
    ryo_language::name_literal(b"SyntaxWarning"),
    ryo_language::name_literal(b"SystemError"),
    ryo_language::name_literal(b"SystemExit"),
    ryo_language::name_literal(b"TabError"),
    ryo_language::name_literal(b"TimeoutError"),
    ryo_language::name_literal(b"True"),
    ryo_language::name_literal(b"TypeError"),
    ryo_language::name_literal(b"UnboundLocalError"),
    ryo_language::name_literal(b"UnicodeDecodeError"),
    ryo_language::name_literal(b"UnicodeEncodeError"),
    ryo_language::name_literal(b"UnicodeError"),
    ryo_language::name_literal(b"UnicodeTranslateError"),
    ryo_language::name_literal(b"UnicodeWarning"),
    ryo_language::name_literal(b"UserWarning"),
    ryo_language::name_literal(b"ValueError"),
    ryo_language::name_literal(b"Warning"),
    ryo_language::name_literal(b"ZeroDivisionError"),
    ryo_language::name_literal(b"__build_class__"),
    ryo_language::name_literal(b"__debug__"),
    ryo_language::name_literal(b"__import__"),
    ryo_language::name_literal(b"abs"),
    ryo_language::name_literal(b"aiter"),
    ryo_language::name_literal(b"all"),
    ryo_language::name_literal(b"anext"),
    ryo_language::name_literal(b"any"),
    ryo_language::name_literal(b"ascii"),
    ryo_language::name_literal(b"bin"),
    ryo_language::name_literal(b"bool"),
    ryo_language::name_literal(b"breakpoint"),
    ryo_language::name_literal(b"bytearray"),
    ryo_language::name_literal(b"bytes"),
    ryo_language::name_literal(b"callable"),
    ryo_language::name_literal(b"chr"),
    ryo_language::name_literal(b"classmethod"),
    ryo_language::name_literal(b"compile"),
    ryo_language::name_literal(b"complex"),
    ryo_language::name_literal(b"copyright"),
    ryo_language::name_literal(b"credits"),
    ryo_language::name_literal(b"delattr"),
    ryo_language::name_literal(b"dict"),
    ryo_language::name_literal(b"dir"),
    ryo_language::name_literal(b"divmod"),
    ryo_language::name_literal(b"enumerate"),
    ryo_language::name_literal(b"eval"),
    ryo_language::name_literal(b"exec"),
    ryo_language::name_literal(b"exit"),
    ryo_language::name_literal(b"filter"),
    ryo_language::name_literal(b"float"),
    ryo_language::name_literal(b"format"),
    ryo_language::name_literal(b"frozendict"),
    ryo_language::name_literal(b"frozenset"),
    ryo_language::name_literal(b"getattr"),
    ryo_language::name_literal(b"globals"),
    ryo_language::name_literal(b"hasattr"),
    ryo_language::name_literal(b"hash"),
    ryo_language::name_literal(b"help"),
    ryo_language::name_literal(b"hex"),
    ryo_language::name_literal(b"id"),
    ryo_language::name_literal(b"input"),
    ryo_language::name_literal(b"int"),
    ryo_language::name_literal(b"isinstance"),
    ryo_language::name_literal(b"issubclass"),
    ryo_language::name_literal(b"iter"),
    ryo_language::name_literal(b"len"),
    ryo_language::name_literal(b"license"),
    ryo_language::name_literal(b"list"),
    ryo_language::name_literal(b"locals"),
    ryo_language::name_literal(b"map"),
    ryo_language::name_literal(b"max"),
    ryo_language::name_literal(b"memoryview"),
    ryo_language::name_literal(b"min"),
    ryo_language::name_literal(b"next"),
    ryo_language::name_literal(b"object"),
    ryo_language::name_literal(b"oct"),
    ryo_language::name_literal(b"open"),
    ryo_language::name_literal(b"ord"),
    ryo_language::name_literal(b"pow"),
    ryo_language::name_literal(b"print"),
    ryo_language::name_literal(b"property"),
    ryo_language::name_literal(b"quit"),
    ryo_language::name_literal(b"range"),
    ryo_language::name_literal(b"repr"),
    ryo_language::name_literal(b"reversed"),
    ryo_language::name_literal(b"round"),
    ryo_language::name_literal(b"sentinel"),
    ryo_language::name_literal(b"set"),
    ryo_language::name_literal(b"setattr"),
    ryo_language::name_literal(b"slice"),
    ryo_language::name_literal(b"sorted"),
    ryo_language::name_literal(b"staticmethod"),
    ryo_language::name_literal(b"str"),
    ryo_language::name_literal(b"sum"),
    ryo_language::name_literal(b"super"),
    ryo_language::name_literal(b"tuple"),
    ryo_language::name_literal(b"type"),
    ryo_language::name_literal(b"vars"),
    ryo_language::name_literal(b"zip"),
];
/// Names introduced after Python 3.0, from the Python library version annotations.
pub(crate) const ADDED_BUILTINS: &[Builtin] = &[
    Builtin {
        name: ryo_language::name_literal(b"callable"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((2_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"BaseExceptionGroup"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((11_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"BlockingIOError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"BrokenPipeError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ChildProcessError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ConnectionAbortedError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ConnectionError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ConnectionRefusedError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ConnectionResetError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"EncodingWarning"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((10_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ExceptionGroup"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((11_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"FileExistsError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"FileNotFoundError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ImportCycleError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((15_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"InterruptedError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"IsADirectoryError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ModuleNotFoundError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((6_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"NotADirectoryError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"PermissionError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ProcessLookupError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"PythonFinalizationError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((13_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"RecursionError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((5_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"ResourceWarning"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((2_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"StopAsyncIteration"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((5_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"TimeoutError"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"aiter"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((10_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"anext"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((10_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"breakpoint"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((7_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"frozendict"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((15_i64).to_le_bytes()),
        },
    },
    Builtin {
        name: ryo_language::name_literal(b"sentinel"),
        since: Version {
            major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes((15_i64).to_le_bytes()),
        },
    },
];
/// Default availability for the remaining Python 3 builtin namespace.
pub(crate) const PYTHON_THREE: Version = Version {
    major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
};
