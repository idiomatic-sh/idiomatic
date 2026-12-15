//! Source provenance labels shared by the reader and independently asserted fixtures.
use super::types::{Builtin, Version};
use ryo_language::NameText;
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

/// Version is inapplicable to non-builtin lexical provenance.
pub(crate) const NOT_APPLICABLE: Version = Version {
    major: ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
};
/// One standard builtin and the first Python 3 release that provided it.
const fn builtin(name: NameText<'static>, since: Version) -> Builtin {
    Builtin { name, since }
}

/// Introduced in Python 3.0.
const PYTHON_3_0: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(0_i64.to_le_bytes()),
};
/// Introduced in Python 3.2.
const PYTHON_3_2: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(2_i64.to_le_bytes()),
};
/// Introduced in Python 3.3.
const PYTHON_3_3: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
};
/// Introduced in Python 3.5.
const PYTHON_3_5: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(5_i64.to_le_bytes()),
};
/// Introduced in Python 3.6.
const PYTHON_3_6: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(6_i64.to_le_bytes()),
};
/// Introduced in Python 3.7.
const PYTHON_3_7: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(7_i64.to_le_bytes()),
};
/// Introduced in Python 3.10.
const PYTHON_3_10: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(10_i64.to_le_bytes()),
};
/// Introduced in Python 3.11.
const PYTHON_3_11: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(11_i64.to_le_bytes()),
};
/// Introduced in Python 3.13.
const PYTHON_3_13: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(13_i64.to_le_bytes()),
};
/// Introduced in Python 3.15.
const PYTHON_3_15: Version = Version {
    major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
    minor: ryo_language::integer_from_le_bytes(15_i64.to_le_bytes()),
};

/// Sorted `CPython` 3.15.0rc2 builtin and default-site inventory. Name interning
/// and reporting share the same introduction versions and declaration order.
pub(crate) const BUILTINS: &[Builtin] = &[
    builtin(NameText("ArithmeticError"), PYTHON_3_0),
    builtin(NameText("AssertionError"), PYTHON_3_0),
    builtin(NameText("AttributeError"), PYTHON_3_0),
    builtin(NameText("BaseException"), PYTHON_3_0),
    builtin(NameText("BaseExceptionGroup"), PYTHON_3_11),
    builtin(NameText("BlockingIOError"), PYTHON_3_3),
    builtin(NameText("BrokenPipeError"), PYTHON_3_3),
    builtin(NameText("BufferError"), PYTHON_3_0),
    builtin(NameText("BytesWarning"), PYTHON_3_0),
    builtin(NameText("ChildProcessError"), PYTHON_3_3),
    builtin(NameText("ConnectionAbortedError"), PYTHON_3_3),
    builtin(NameText("ConnectionError"), PYTHON_3_3),
    builtin(NameText("ConnectionRefusedError"), PYTHON_3_3),
    builtin(NameText("ConnectionResetError"), PYTHON_3_3),
    builtin(NameText("DeprecationWarning"), PYTHON_3_0),
    builtin(NameText("EOFError"), PYTHON_3_0),
    builtin(NameText("Ellipsis"), PYTHON_3_0),
    builtin(NameText("EncodingWarning"), PYTHON_3_10),
    builtin(NameText("EnvironmentError"), PYTHON_3_0),
    builtin(NameText("Exception"), PYTHON_3_0),
    builtin(NameText("ExceptionGroup"), PYTHON_3_11),
    builtin(NameText("False"), PYTHON_3_0),
    builtin(NameText("FileExistsError"), PYTHON_3_3),
    builtin(NameText("FileNotFoundError"), PYTHON_3_3),
    builtin(NameText("FloatingPointError"), PYTHON_3_0),
    builtin(NameText("FutureWarning"), PYTHON_3_0),
    builtin(NameText("GeneratorExit"), PYTHON_3_0),
    builtin(NameText("IOError"), PYTHON_3_0),
    builtin(NameText("ImportCycleError"), PYTHON_3_15),
    builtin(NameText("ImportError"), PYTHON_3_0),
    builtin(NameText("ImportWarning"), PYTHON_3_0),
    builtin(NameText("IndentationError"), PYTHON_3_0),
    builtin(NameText("IndexError"), PYTHON_3_0),
    builtin(NameText("InterruptedError"), PYTHON_3_3),
    builtin(NameText("IsADirectoryError"), PYTHON_3_3),
    builtin(NameText("KeyError"), PYTHON_3_0),
    builtin(NameText("KeyboardInterrupt"), PYTHON_3_0),
    builtin(NameText("LookupError"), PYTHON_3_0),
    builtin(NameText("MemoryError"), PYTHON_3_0),
    builtin(NameText("ModuleNotFoundError"), PYTHON_3_6),
    builtin(NameText("NameError"), PYTHON_3_0),
    builtin(NameText("None"), PYTHON_3_0),
    builtin(NameText("NotADirectoryError"), PYTHON_3_3),
    builtin(NameText("NotImplemented"), PYTHON_3_0),
    builtin(NameText("NotImplementedError"), PYTHON_3_0),
    builtin(NameText("OSError"), PYTHON_3_0),
    builtin(NameText("OverflowError"), PYTHON_3_0),
    builtin(NameText("PendingDeprecationWarning"), PYTHON_3_0),
    builtin(NameText("PermissionError"), PYTHON_3_3),
    builtin(NameText("ProcessLookupError"), PYTHON_3_3),
    builtin(NameText("PythonFinalizationError"), PYTHON_3_13),
    builtin(NameText("RecursionError"), PYTHON_3_5),
    builtin(NameText("ReferenceError"), PYTHON_3_0),
    builtin(NameText("ResourceWarning"), PYTHON_3_2),
    builtin(NameText("RuntimeError"), PYTHON_3_0),
    builtin(NameText("RuntimeWarning"), PYTHON_3_0),
    builtin(NameText("StopAsyncIteration"), PYTHON_3_5),
    builtin(NameText("StopIteration"), PYTHON_3_0),
    builtin(NameText("SyntaxError"), PYTHON_3_0),
    builtin(NameText("SyntaxWarning"), PYTHON_3_0),
    builtin(NameText("SystemError"), PYTHON_3_0),
    builtin(NameText("SystemExit"), PYTHON_3_0),
    builtin(NameText("TabError"), PYTHON_3_0),
    builtin(NameText("TimeoutError"), PYTHON_3_3),
    builtin(NameText("True"), PYTHON_3_0),
    builtin(NameText("TypeError"), PYTHON_3_0),
    builtin(NameText("UnboundLocalError"), PYTHON_3_0),
    builtin(NameText("UnicodeDecodeError"), PYTHON_3_0),
    builtin(NameText("UnicodeEncodeError"), PYTHON_3_0),
    builtin(NameText("UnicodeError"), PYTHON_3_0),
    builtin(NameText("UnicodeTranslateError"), PYTHON_3_0),
    builtin(NameText("UnicodeWarning"), PYTHON_3_0),
    builtin(NameText("UserWarning"), PYTHON_3_0),
    builtin(NameText("ValueError"), PYTHON_3_0),
    builtin(NameText("Warning"), PYTHON_3_0),
    builtin(NameText("ZeroDivisionError"), PYTHON_3_0),
    builtin(NameText("__build_class__"), PYTHON_3_0),
    builtin(NameText("__debug__"), PYTHON_3_0),
    builtin(NameText("__import__"), PYTHON_3_0),
    builtin(NameText("abs"), PYTHON_3_0),
    builtin(NameText("aiter"), PYTHON_3_10),
    builtin(NameText("all"), PYTHON_3_0),
    builtin(NameText("anext"), PYTHON_3_10),
    builtin(NameText("any"), PYTHON_3_0),
    builtin(NameText("ascii"), PYTHON_3_0),
    builtin(NameText("bin"), PYTHON_3_0),
    builtin(NameText("bool"), PYTHON_3_0),
    builtin(NameText("breakpoint"), PYTHON_3_7),
    builtin(NameText("bytearray"), PYTHON_3_0),
    builtin(NameText("bytes"), PYTHON_3_0),
    builtin(NameText("callable"), PYTHON_3_2),
    builtin(NameText("chr"), PYTHON_3_0),
    builtin(NameText("classmethod"), PYTHON_3_0),
    builtin(NameText("compile"), PYTHON_3_0),
    builtin(NameText("complex"), PYTHON_3_0),
    builtin(NameText("copyright"), PYTHON_3_0),
    builtin(NameText("credits"), PYTHON_3_0),
    builtin(NameText("delattr"), PYTHON_3_0),
    builtin(NameText("dict"), PYTHON_3_0),
    builtin(NameText("dir"), PYTHON_3_0),
    builtin(NameText("divmod"), PYTHON_3_0),
    builtin(NameText("enumerate"), PYTHON_3_0),
    builtin(NameText("eval"), PYTHON_3_0),
    builtin(NameText("exec"), PYTHON_3_0),
    builtin(NameText("exit"), PYTHON_3_0),
    builtin(NameText("filter"), PYTHON_3_0),
    builtin(NameText("float"), PYTHON_3_0),
    builtin(NameText("format"), PYTHON_3_0),
    builtin(NameText("frozendict"), PYTHON_3_15),
    builtin(NameText("frozenset"), PYTHON_3_0),
    builtin(NameText("getattr"), PYTHON_3_0),
    builtin(NameText("globals"), PYTHON_3_0),
    builtin(NameText("hasattr"), PYTHON_3_0),
    builtin(NameText("hash"), PYTHON_3_0),
    builtin(NameText("help"), PYTHON_3_0),
    builtin(NameText("hex"), PYTHON_3_0),
    builtin(NameText("id"), PYTHON_3_0),
    builtin(NameText("input"), PYTHON_3_0),
    builtin(NameText("int"), PYTHON_3_0),
    builtin(NameText("isinstance"), PYTHON_3_0),
    builtin(NameText("issubclass"), PYTHON_3_0),
    builtin(NameText("iter"), PYTHON_3_0),
    builtin(NameText("len"), PYTHON_3_0),
    builtin(NameText("license"), PYTHON_3_0),
    builtin(NameText("list"), PYTHON_3_0),
    builtin(NameText("locals"), PYTHON_3_0),
    builtin(NameText("map"), PYTHON_3_0),
    builtin(NameText("max"), PYTHON_3_0),
    builtin(NameText("memoryview"), PYTHON_3_0),
    builtin(NameText("min"), PYTHON_3_0),
    builtin(NameText("next"), PYTHON_3_0),
    builtin(NameText("object"), PYTHON_3_0),
    builtin(NameText("oct"), PYTHON_3_0),
    builtin(NameText("open"), PYTHON_3_0),
    builtin(NameText("ord"), PYTHON_3_0),
    builtin(NameText("pow"), PYTHON_3_0),
    builtin(NameText("print"), PYTHON_3_0),
    builtin(NameText("property"), PYTHON_3_0),
    builtin(NameText("quit"), PYTHON_3_0),
    builtin(NameText("range"), PYTHON_3_0),
    builtin(NameText("repr"), PYTHON_3_0),
    builtin(NameText("reversed"), PYTHON_3_0),
    builtin(NameText("round"), PYTHON_3_0),
    builtin(NameText("sentinel"), PYTHON_3_15),
    builtin(NameText("set"), PYTHON_3_0),
    builtin(NameText("setattr"), PYTHON_3_0),
    builtin(NameText("slice"), PYTHON_3_0),
    builtin(NameText("sorted"), PYTHON_3_0),
    builtin(NameText("staticmethod"), PYTHON_3_0),
    builtin(NameText("str"), PYTHON_3_0),
    builtin(NameText("sum"), PYTHON_3_0),
    builtin(NameText("super"), PYTHON_3_0),
    builtin(NameText("tuple"), PYTHON_3_0),
    builtin(NameText("type"), PYTHON_3_0),
    builtin(NameText("vars"), PYTHON_3_0),
    builtin(NameText("zip"), PYTHON_3_0),
];
