load("python/ruff/noqa-directives.star", "suppress")

LIT_QNS = ["typing.Literal", "typing_extensions.Literal"]
MYPY_ARGS = [
    "mypy_extensions.Arg",
    "mypy_extensions.DefaultArg",
    "mypy_extensions.NamedArg",
    "mypy_extensions.DefaultNamedArg",
    "mypy_extensions.VarArg",
    "mypy_extensions.KwArg",
]
ANN_OWNERS = ["ann-assign", "arg", "function-def", "async-function-def"]
NON_ANN_STMTS = [
    "call", "expr", "assign", "aug-assign", "return", "yield", "yield-from",
    "assert", "raise", "delete", "import", "import-from", "global", "nonlocal",
    "pass", "break", "continue", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp",
]
NON_FN_CONTAINERS = NON_ANN_STMTS + ["arguments", "ann-assign", "dict", "list", "tuple", "set", "bin-op", "compare", "bool-op", "subscript", "attribute"]
NON_ARG_ANN_CONTAINERS = NON_ANN_STMTS + ["dict", "list", "tuple", "set", "bin-op", "compare", "bool-op", "subscript", "attribute"]
NON_RET_CONTAINERS = NON_ANN_STMTS + ["arguments", "ann-assign"]

def future_ann():
    return field("body", "import-from").has(
        field("module", "identifier", text = "__future__"),
        field("names", "alias").has(field("name", "identifier", text = "annotations")),
    ).first()

def no_literal_sub():
    return ancestor("subscript").has(field("value", ["name", "attribute"], qualified_name = LIT_QNS).first())

def future_direct_arm(owner, fld, out):
    s = field(fld, "constant").has(child("string-part"))
    return select.ast("module").has(future_ann(), contains(owner, outside = out).has(s)).emit(s)

def future_nested_arm(owner, fld, out):
    s = contains("constant", outside = out).has(child("string-part")).no(no_literal_sub())
    a = field(fld, not_("call"))
    return select.ast("module").has(
        future_ann(),
        s.has(ancestor(owner).has(a)),
    ).has(s.start.is_(ge(a.start)), s.end.is_(le(a.end))).emit(s)

def pyi_direct_arm(owner, fld):
    s = field(fld, "constant").has(child("string-part"))
    return select.glob("**", path_suffixes = ".pyi").ast(owner).has(s).emit(s)

def pyi_nested_arm(owner, fld):
    s = contains("constant", outside = NON_ANN_STMTS).has(child("string-part")).no(no_literal_sub())
    return select.glob("**", path_suffixes = ".pyi").ast(owner).has(field(fld, not_("call")).has(s)).emit(s)

def arm12():
    s = field("annotation", "constant").has(child("string-part"))
    return select.ast("ann-assign").has(s, ancestor(["function-def", "async-function-def"], outside = "class-def")).emit(s)

def arm13():
    s = contains("constant", outside = "call").has(child("string-part")).no(no_literal_sub())
    return select.ast("ann-assign").has(field("annotation", not_("call")).has(s), ancestor(["function-def", "async-function-def"], outside = "class-def")).emit(s)

def arm14():
    s = field("value", "constant").has(child("string-part"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ["typing.TypedDict", "typing_extensions.TypedDict"]).first(),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = not_(["total", "closed"])), s.first())),
        ancestor(ANN_OWNERS),
    ).emit(s)

def arm15():
    s = field("values", "constant").has(child("string-part"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ["typing.TypedDict", "typing_extensions.TypedDict"]).first(),
        child("call-arguments").has(child("dict").has(s)),
        ancestor(ANN_OWNERS),
    ).emit(s)

def arm16():
    s = field("elts", "constant").has(child("string-part"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ["typing.NamedTuple", "typing_extensions.NamedTuple"]).first(),
        child("call-arguments").has(child("list").has(field("elts", "tuple").has(s))),
        ancestor(ANN_OWNERS),
    ).has(s.field_index.is_(1)).emit(s)

def arm17():
    s = contains("constant").has(child("string-part"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ["typing.NamedTuple", "typing_extensions.NamedTuple"]).first(),
        child("call-arguments").has(child("keyword").has(s)),
        ancestor(ANN_OWNERS),
    ).emit(s)

def arm18():
    s = child("constant").has(child("string-part"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = MYPY_ARGS).first(),
        child("call-arguments").has(s),
        ancestor(ANN_OWNERS),
    ).has(s.field_index.is_(0)).emit(s)

def arm19():
    s = field("value", "constant").has(child("string-part"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = MYPY_ARGS).first(),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "type"), s.first())),
        ancestor(ANN_OWNERS),
    ).emit(s)

def arm20():
    s = select.ast("constant")
    return s.has(child("string-part"), ancestor(ANN_OWNERS)).no(
        parent(["expr", "assign", "aug-assign", "return", "assert", "raise", "yield", "yield-from"]),
    ).has(s.string_decoded.matches(not_(r"^(?:[ \t\r\n]|\x5c\r?\n)*[a-zA-Z_](?:[a-zA-Z0-9_.\[\], |()'\x22*+ \t\r\n\x2d]|#[^\n]*|\x5c\r?\n)*$")))

def arm21():
    s = field("elts", "constant").has(child("string-part"))
    return select.ast("subscript").has(
        field("value", ["name", "attribute"], qualified_name = ["typing.Annotated", "typing_extensions.Annotated"]).first(),
        field("slice", "tuple").has(s),
    ).has(s.field_index.is_(ge(1))).emit(s)

def arm22():
    e = field("elts")
    s = contains("constant").has(child("string-part"))
    return select.ast("subscript").has(
        field("value", ["name", "attribute"], qualified_name = ["typing.Annotated", "typing_extensions.Annotated"]).first(),
        field("slice", "tuple").has(e.has(s)),
    ).has(e.field_index.is_(ge(1))).emit(s)

QUERY = query(
    [
        future_direct_arm(["function-def", "async-function-def"], "returns", NON_FN_CONTAINERS),
        future_nested_arm(["function-def", "async-function-def"], "returns", NON_RET_CONTAINERS),
        future_direct_arm(["arg", "ann-assign"], "annotation", NON_ARG_ANN_CONTAINERS),
        future_nested_arm(["arg", "ann-assign"], "annotation", NON_ANN_STMTS),
        pyi_direct_arm(["function-def", "async-function-def"], "returns"),
        pyi_nested_arm(["function-def", "async-function-def"], "returns"),
        pyi_direct_arm(["arg", "ann-assign"], "annotation"),
        pyi_nested_arm(["arg", "ann-assign"], "annotation"),
        arm12(),
        arm13(),
        arm14(),
        arm15(),
        arm16(),
        arm17(),
        arm18(),
        arm19(),
    ],
    unless = [arm20(), arm21(), arm22()],
    suppress = suppress(["UP037"]),
)
