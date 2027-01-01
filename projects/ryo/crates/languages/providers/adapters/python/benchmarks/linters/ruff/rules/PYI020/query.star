load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = child("constant")
    return select.glob("**", path_suffixes = ".pyi").ast("ann-assign").has(field("annotation", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.bool"), child("call-arguments").has(s.has(child("string-part"))))).has(s.string_decoded.matches(r"^[A-Za-z_][A-Za-z0-9_.\[\], |]*$")).emit(s)

QUERY = query(
    [
        select.glob("**", path_suffixes = ".pyi").ast("constant").has(field("value", ["name", "attribute", "subscript", "bin-op", "constant", "tuple", "list", "call", "unary-op", "bool-op", "if-exp", "dict", "set", "starred", "lambda", "joined-str", "list-comp", "set-comp", "dict-comp", "generator-exp"])),
        arm0(),
    ],
    suppress = suppress(["PYI020"]),
)
