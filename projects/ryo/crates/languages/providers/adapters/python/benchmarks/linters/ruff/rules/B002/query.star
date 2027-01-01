load("python/ruff/noqa-directives.star", "suppress")

TYPING_CALLS = [
    "typing.cast", "typing_extensions.cast",
    "typing.TypeVar", "typing_extensions.TypeVar",
    "typing.NewType", "typing_extensions.NewType",
    "typing.NamedTuple", "typing_extensions.NamedTuple",
    "typing.TypedDict", "typing_extensions.TypedDict",
    "typing.TypeAliasType", "typing_extensions.TypeAliasType",
]

def arm0():
    t = contains("string", matches = not_(r"^(?i)[a-z]*b"), capture = r"((?:\+\+|--)[A-Za-z_][A-Za-z0-9_]*)")
    return select.ast("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = ["typing.TypeAlias", "typing_extensions.TypeAlias"]), field("value", "constant").has(t)).emit(t)

def arm1():
    u = contains("unary-op").has(field("operand", "unary-op"), ancestor("constant"))
    return select.ast("call").has(u).no(field("func", ["name", "attribute"], qualified_name = TYPING_CALLS)).emit(u)

QUERY = query(
    [
        select.ast("unary-op", tag = "plus").has(field("operand", "unary-op", tag = "plus")),
        select.ast("unary-op", tag = "minus").has(field("operand", "unary-op", tag = "minus")),
        arm0(),
    ],
    unless = arm1(),
    suppress = suppress(["B002"]),
)
