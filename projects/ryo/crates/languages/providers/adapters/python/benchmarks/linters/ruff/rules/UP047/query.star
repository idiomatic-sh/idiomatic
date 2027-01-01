load("python/ruff/noqa-directives.star", "suppress")

TV_QNS = ["typing.TypeVar", "typing_extensions.TypeVar", "typing.ParamSpec", "typing_extensions.ParamSpec", "typing.TypeVarTuple", "typing_extensions.TypeVarTuple"]
ANYSTR_QNS = ["typing.AnyStr", "typing_extensions.AnyStr"]
FN_KINDS = ["function-def", "async-function-def"]

def tv_decl():
    return declaration("name").has(
        parent("assign").has(
            parent("module"),
            field("value", "call").has(
                field("func", ["name", "attribute"], qualified_name = TV_QNS).first(),
            ).no(
                child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "default"))),
            ).first(),
        ),
    )

def arm0():
    mn = field("name", "identifier")
    fa = field("args", "arguments")
    return select.ast(FN_KINDS).has(
        parent("module"),
        mn,
        fa.has(contains("arg").has(field("annotation", "name").has(tv_decl()))),
    ).no(field("type-params")).emit(mn).span(mn, fa)

def arm1():
    mn = field("name", "identifier")
    fa = field("args", "arguments")
    return select.ast(FN_KINDS).has(
        parent("module"),
        mn,
        fa.has(contains("name").has(ancestor("arg").no(field("annotation", "constant")), tv_decl())),
    ).no(field("type-params")).emit(mn).span(mn, fa)

def arm2():
    r = select.ast(["name", "attribute"], qualified_name = ANYSTR_QNS)
    fa = ancestor("arguments", outside = ["function-def", "async-function-def", "class-def"])
    mn = field("name", "identifier")
    return r.has(
        ancestor("arg", outside = ["expr", "assign", "ann-assign", "aug-assign", "return", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "raise", "assert", "delete", "yield", "yield-from", "match", "class-def", "function-def", "async-function-def"]).has(
            fa.has(parent(FN_KINDS).has(parent("module"), mn).no(field("type-params"))),
        ),
    ).emit(mn).span(mn, fa)

def arm3():
    r = select.ast(["name", "attribute"], qualified_name = ANYSTR_QNS)
    fa = ancestor("arguments", outside = ["function-def", "async-function-def", "class-def"])
    mn = field("name", "identifier")
    return r.has(
        ancestor("arg", outside = ["expr", "assign", "ann-assign", "aug-assign", "return", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "raise", "assert", "delete", "yield", "yield-from", "match", "class-def", "function-def", "async-function-def"]).has(
            fa.has(
                parent(FN_KINDS).has(
                    mn,
                    parent("module").has(
                        contains("name", static_name = ["str", "bytes"], binding_access = ["declaration", "write"], scope_id = 0).first(),
                    ),
                ),
            ),
        ),
    ).emit(mn).span(mn, fa)

QUERY = query(
    [arm0(), arm1(), arm2()],
    unless = [arm3()],
    suppress = suppress(["UP047"]),
)
