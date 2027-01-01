load("python/ruff/noqa-directives.star", "suppress")

MUTABLE_KINDS = ["list", "dict", "set", "list-comp", "dict-comp", "set-comp", "call"]
IMMUTABLE_SUB_QNS = [
    "builtins.frozenset", "builtins.tuple", "builtins.frozendict",
    "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container",
    "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible",
    "collections.abc.Sequence", "collections.abc.Set",
    "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection",
    "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal",
    "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible",
    "typing.Sequence", "typing.Tuple",
]
IMMUTABLE_QNS = [
    "collections.abc.Sized", "typing.LiteralString", "typing.Sized",
    "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float",
    "builtins.int", "builtins.object", "builtins.range", "builtins.str",
] + IMMUTABLE_SUB_QNS

def arm0():
    f = field("func", ["name", "attribute"])
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("call").has(
        parent("parameter-with-default").has(parent("arguments").has(parent(["function-def", "async-function-def"]))),
        f,
    ).has(f.qualified_name.is_(["builtins.list", "builtins.set", "builtins.dict", "collections.Counter", "collections.OrderedDict", "collections.defaultdict", "collections.deque"]))

def unless_param(arg_branch, extra_conds = None):
    d = child(MUTABLE_KINDS)
    base = select.ast("parameter-with-default").has(d.last(), child("arg").has(arg_branch).first())
    if extra_conds != None:
        base = base.has(*extra_conds)
    return base.emit(d)

def arm1():
    return unless_param(field("annotation", ["name", "attribute"], qualified_name = IMMUTABLE_QNS))

def arm2():
    return unless_param(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = IMMUTABLE_SUB_QNS).first()))

def arm3(branch):
    l = field("left", ["constant", "name", "attribute"])
    r = field("right", ["constant", "name", "attribute"])
    if branch == 0:
        conds = [l.text.is_("None"), r.text.is_("None")]
    elif branch == 1:
        conds = [l.text.is_("None"), r.qualified_name.is_(IMMUTABLE_QNS)]
    elif branch == 2:
        conds = [l.qualified_name.is_(IMMUTABLE_QNS), r.text.is_("None")]
    else:
        conds = [l.qualified_name.is_(IMMUTABLE_QNS), r.qualified_name.is_(IMMUTABLE_QNS)]
    return unless_param(field("annotation", "bin-op", tag = "vbar").has(l, r), conds)

def arm4(branch):
    e0 = field("elts", ["constant", "name", "attribute"])
    e1 = field("elts", ["constant", "name", "attribute"])
    if branch == 0:
        conds = [e0.text.is_("None"), e1.text.is_("None")]
    elif branch == 1:
        conds = [e0.text.is_("None"), e1.qualified_name.is_(IMMUTABLE_QNS)]
    elif branch == 2:
        conds = [e0.qualified_name.is_(IMMUTABLE_QNS), e1.text.is_("None")]
    else:
        conds = [e0.qualified_name.is_(IMMUTABLE_QNS), e1.qualified_name.is_(IMMUTABLE_QNS)]
    return unless_param(
        field("annotation", "subscript").has(
            field("value", ["name", "attribute"], qualified_name = "typing.Union").first(),
            field("slice", "tuple").has(e0.first(), e1.last()).count(field("elts"), 2),
        ),
        [e0.field_index.is_(0), e1.field_index.is_(1)] + conds,
    )

def arm5(branch):
    e0 = field("elts", ["constant", "name", "attribute"])
    cond = e0.text.is_("None") if branch == 0 else e0.qualified_name.is_(IMMUTABLE_QNS)
    return unless_param(
        field("annotation", "subscript").has(
            field("value", ["name", "attribute"], qualified_name = "typing.Optional").first(),
            field("slice", "subscript").has(
                field("value", ["name", "attribute"], qualified_name = ["typing.Annotated", "typing_extensions.Annotated"]).first(),
                field("slice", "tuple").has(e0),
            ),
        ),
        [e0.field_index.is_(0), cond],
    )

def arm6(branch):
    e0 = field("slice", ["constant", "name", "attribute"])
    cond = e0.text.is_("None") if branch == 0 else e0.qualified_name.is_(IMMUTABLE_QNS)
    return unless_param(
        field("annotation", "subscript").has(
            field("value", ["name", "attribute"], qualified_name = "typing.Optional").first(),
            e0,
        ),
        [cond],
    )

QUERY = query(
    [
        select.glob("**", path_matches = not_(r"\.pyi$")).ast(["list", "dict", "set", "list-comp", "dict-comp", "set-comp"]).has(parent("parameter-with-default").has(parent("arguments").has(parent(["function-def", "async-function-def"])))),
        arm0(),
    ],
    unless = [arm1(), arm2()] + [arm3(b) for b in range(4)] + [arm4(b) for b in range(4)] + [arm5(0), arm5(1), arm6(0), arm6(1)],
    suppress = suppress(["B006"]),
)
