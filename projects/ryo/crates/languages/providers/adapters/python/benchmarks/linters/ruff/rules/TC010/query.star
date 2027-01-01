load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = child("constant").has(child(["string-part", "bytes-part"]))
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("bin-op", tag = "vbar").has(s).no(
        ancestor("if").has(field("test", ["name", "attribute"], text = "TYPE_CHECKING")),
        ancestor("if").has(field("test", "attribute", ends_with = ".TYPE_CHECKING")),
        ancestor("type-alias"),
        ancestor(["type-var", "type-var-tuple", "param-spec"]),
        ancestor("module").has(field("body", "import-from").has(field("module", "identifier", text = "__future__"), field("names", "alias").has(field("name", "identifier", text = "annotations")))),
    ).emit(s)

def arm2():
    s = child("constant").has(child(["string-part", "bytes-part"]))
    return select.ast("bin-op", tag = "vbar").has(s).no(
        ancestor("ann-assign"),
        ancestor("arg"),
        ancestor(["function-def", "async-function-def"]).has(field("returns")),
        ancestor("subscript"),
        ancestor("call"),
    ).emit(s)

def arm4():
    s = contains("constant").has(child(["string-part", "bytes-part"]), parent("bin-op", tag = "vbar"))
    return select.ast("ann-assign").has(field("annotation").has(s), ancestor(["function-def", "async-function-def"])).emit(s)

def arm8():
    s = contains("constant").has(child(["string-part", "bytes-part"]), parent("bin-op", tag = "vbar"))
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ["typing.TypeVar", "typing_extensions.TypeVar", "typing.NewType", "typing_extensions.NewType", "typing.TypeAliasType", "typing_extensions.TypeAliasType"]).first(),
        s,
    ).no(
        ancestor("if").has(field("test", ["name", "attribute"], text = "TYPE_CHECKING")),
        ancestor("if").has(field("test", "attribute", ends_with = ".TYPE_CHECKING")),
        ancestor("type-alias"),
        ancestor(["type-var", "type-var-tuple", "param-spec"]),
    ).emit(s)

def arm10():
    e = field("elts")
    s = contains("constant").has(child(["string-part", "bytes-part"]))
    return select.ast("subscript").has(
        field("value", ["name", "attribute"], qualified_name = ["typing.Annotated", "typing_extensions.Annotated"]).first(),
        field("slice", "tuple").has(e.has(s)),
    ).has(e.field_index.is_(gt(0))).emit(s)

QUERY = query(
    [
        arm0(),
        arm8(),
    ],
    unless = [
        arm2(),
        arm4(),
        arm10(),
    ],
    suppress = suppress(["TC010"]),
)
