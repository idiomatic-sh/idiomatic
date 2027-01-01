load("python/ruff/noqa-directives.star", "suppress")

TV_QNS = ["typing.TypeVar", "typing_extensions.TypeVar", "typing.ParamSpec", "typing_extensions.ParamSpec", "_typeshed.TypeVar", "_typeshed.ParamSpec"]

def kw_true(name):
    return child("keyword").has(field("arg", "identifier", text = name), field("value", "constant", text = "True").first())

def arm0():
    f = field("func", ["name", "attribute"], qualified_name = TV_QNS)
    return select.ast("call").has(
        f,
        parent("assign"),
        child("call-arguments").has(kw_true("covariant").first(), kw_true("contravariant").first()),
    ).emit(f)

QUERY = query(
    arm0(),
    suppress = suppress(["PLC0131"]),
)
