load("python/ruff/noqa-directives.star", "suppress")

MUTABLE_CALLS = [
    "builtins.list",
    "builtins.dict",
    "builtins.set",
    "collections.Counter",
    "collections.OrderedDict",
    "collections.defaultdict",
    "collections.deque",
]

def fromkeys_call(arg_branch):
    a = field("func", "attribute", static_name = "fromkeys")
    recv = field("value", ["name", "attribute"], qualified_name = "builtins.dict")
    return select.ast("call").has(
        a.has(recv.first()),
        child("call-arguments").has(
            arg_branch.no(before(not_("keyword"))).count(after(not_("keyword")), 1),
        ),
    )

QUERY = query(
    [
        fromkeys_call(child(["list", "dict", "set", "list-comp", "dict-comp", "set-comp"])),
        fromkeys_call(child("call").has(field("func", ["name", "attribute"], qualified_name = MUTABLE_CALLS))),
        fromkeys_call(child("call").has(field("func", "subscript").has(field("value", ["name", "attribute"], qualified_name = MUTABLE_CALLS).first()))),
    ],
    suppress = suppress(["RUF024"]),
)
