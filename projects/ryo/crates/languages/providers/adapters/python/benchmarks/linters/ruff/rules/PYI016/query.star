load("python/ruff/noqa-directives.star", "suppress")

UNION_NAMES = ["typing.Union", "typing_extensions.Union", "_typeshed.Union"]
OPT_NAMES = ["typing.Optional", "typing_extensions.Optional", "_typeshed.Optional"]
UNION_OR_OPT = UNION_NAMES + OPT_NAMES
TYPING_SUBSCRIPTS = UNION_OR_OPT + [
    "typing.Annotated",
    "typing_extensions.Annotated",
    "typing.TypedDict",
    "typing_extensions.TypedDict",
    "builtins.list",
    "builtins.dict",
    "builtins.set",
    "builtins.frozenset",
    "builtins.tuple",
    "builtins.type",
]
TYPE_CALLS = [
    "typing.TypeVar",
    "typing_extensions.TypeVar",
    "typing.TypedDict",
    "typing_extensions.TypedDict",
    "typing.NamedTuple",
    "typing_extensions.NamedTuple",
    "typing.TypeAliasType",
    "typing_extensions.TypeAliasType",
    "typing.NewType",
    "typing_extensions.NewType",
    "typing.cast",
    "typing_extensions.cast",
    "mypy_extensions.Arg",
    "mypy_extensions.DefaultArg",
    "mypy_extensions.NamedArg",
    "mypy_extensions.DefaultNamedArg",
    "mypy_extensions.VarArg",
    "mypy_extensions.KwArg",
]
PIPE = [("bin-op", "left", {"op": "|"}), ("bin-op", "right", {"op": "|"})]

# Union wrapper shapes:
# 0: bare leaf
# 1: Union/Optional[leaf] (through PIPE)
# 2: Union[(..., leaf, ...)] (through PIPE)
# 3..6: 2-level combinations of (1, 2)
SHAPES = [(), (1,), (2,), (1, 1), (1, 2), (2, 1), (2, 2)]

def attach_wrapped(outer_field, steps, leaf, use_pipe):
    # Builds field(outer_field, ...) -> [Union/Optional subscript wrappers according to `steps`] -> leaf.
    # `leaf` is a tuple (kind, kwargs_dict) or already-built leaf branch? We build bottom-up from leaf!
    if len(steps) == 0:
        return leaf
    # Build from innermost step outward:
    inner = leaf
    for idx in range(len(steps) - 1, -1, -1):
        st = steps[idx]
        if st == 1:
            # subscript(value in UNION_OR_OPT, slice(through=PIPE) -> inner)
            val = field("value", ["name", "attribute"], qualified_name = UNION_OR_OPT).first()
            if idx == 0:
                if use_pipe:
                    inner = field(outer_field, "subscript", through = PIPE).has(val, inner)
                else:
                    inner = field(outer_field, "subscript").has(val, inner)
            else:
                prev_st = steps[idx - 1]
                if prev_st == 1:
                    inner = field("slice", "subscript", through = PIPE).has(val, inner)
                else:
                    inner = field("elts", "subscript", through = PIPE).has(val, inner)
        else:
            # subscript(value in UNION_NAMES, slice = tuple(elts(through=PIPE) -> inner))
            val = field("value", ["name", "attribute"], qualified_name = UNION_NAMES).first()
            sl = field("slice", "tuple").has(inner)
            if idx == 0:
                if use_pipe:
                    inner = field(outer_field, "subscript", through = PIPE).has(val, sl)
                else:
                    inner = field(outer_field, "subscript").has(val, sl)
            else:
                prev_st = steps[idx - 1]
                if prev_st == 1:
                    inner = field("slice", "subscript", through = PIPE).has(val, sl)
                else:
                    inner = field("elts", "subscript", through = PIPE).has(val, sl)
    return inner

def make_leaf(outer_field, steps, use_pipe, kind = "*", **preds):
    if len(steps) == 0:
        if use_pipe:
            return field(outer_field, kind, through = PIPE, **preds)
        return field(outer_field, kind, **preds)
    last_st = steps[-1]
    if last_st == 1:
        return field("slice", kind, through = PIPE, **preds)
    return field("elts", kind, through = PIPE, **preds)

def make_opt_leaf(outer_field, steps, use_pipe):
    ov = field("value", ["name", "attribute"], qualified_name = OPT_NAMES).first()
    os = make_leaf(outer_field, steps, use_pipe, "subscript")
    return (os, ov, os.has(ov))

def pipe_dup_arms():
    arms = []
    for s1 in SHAPES:
        for s2 in SHAPES:
            if len(s1) + len(s2) > 2:
                continue
            m2 = make_leaf("right", s2, True)
            m1 = make_leaf("left", s1, True, expression_key = m2.expression_key)
            b1 = attach_wrapped("left", s1, m1, True).first()
            b2 = attach_wrapped("right", s2, m2, True)
            arms.append(select.ast("bin-op", op = "|").has(b2, b1).emit(m2))
    return arms

def union_dup_arms():
    arms = []
    for s1 in SHAPES:
        for s2 in SHAPES:
            if len(s1) + len(s2) > 2:
                continue
            m2 = make_leaf("elts", s2, True)
            m1 = make_leaf("elts", s1, True, expression_key = m2.expression_key, start = lt(m2.start))
            b1 = attach_wrapped("elts", s1, m1, True).first()
            b2 = attach_wrapped("elts", s2, m2, True)
            arms.append(
                select.ast("subscript").has(
                    field("value", ["name", "attribute"], qualified_name = UNION_NAMES).first(),
                    field("slice", "tuple").has(b2, b1),
                ).emit(m2)
            )
    return arms

def opt_none_arms():
    arms = []
    shallow = [(), (1,), (2,)]
    # Optional[None] and Optional[Optional[...]]
    for s2 in shallow:
        c2 = make_leaf("slice", s2, True, "constant", text = "None")
        arms.append(
            select.ast("subscript").has(
                field("value", ["name", "attribute"], qualified_name = OPT_NAMES).first(),
                attach_wrapped("slice", s2, c2, True),
            ).emit(c2)
        )
        (_, ov2, opt_b2) = make_opt_leaf("slice", s2, True)
        arms.append(
            select.ast("subscript").has(
                field("value", ["name", "attribute"], qualified_name = OPT_NAMES).first(),
                attach_wrapped("slice", s2, opt_b2, True),
            ).emit(ov2)
        )
    # bin-op | combinations: opt|none, none|opt, opt|opt
    for s1 in shallow:
        for s2 in shallow:
            if len(s1) + len(s2) > 1:
                continue
            (_, _, ob1) = make_opt_leaf("left", s1, True)
            c2 = make_leaf("right", s2, True, "constant", text = "None")
            arms.append(
                select.ast("bin-op", op = "|").has(
                    attach_wrapped("left", s1, ob1, True),
                    attach_wrapped("right", s2, c2, True),
                ).emit(c2)
            )
            c1 = make_leaf("left", s1, True, "constant", text = "None")
            (_, ov2, ob2) = make_opt_leaf("right", s2, True)
            arms.append(
                select.ast("bin-op", op = "|").has(
                    attach_wrapped("left", s1, c1, True),
                    attach_wrapped("right", s2, ob2, True),
                ).emit(ov2)
            )
            (_, _, ob1b) = make_opt_leaf("left", s1, True)
            (_, ov2b, ob2b) = make_opt_leaf("right", s2, True)
            arms.append(
                select.ast("bin-op", op = "|").has(
                    attach_wrapped("left", s1, ob1b, True),
                    attach_wrapped("right", s2, ob2b, True),
                ).emit(ov2b)
            )
    # Union[(...)] combinations: opt+none, none+opt, opt+opt
    for s1 in shallow:
        for s2 in shallow:
            if len(s1) + len(s2) > 1:
                continue
            c2 = make_leaf("elts", s2, True, "constant", text = "None")
            ov1 = field("value", ["name", "attribute"], qualified_name = OPT_NAMES).first()
            os1 = make_leaf("elts", s1, True, "subscript", start = lt(c2.start))
            arms.append(
                select.ast("subscript").has(
                    field("value", ["name", "attribute"], qualified_name = UNION_NAMES).first(),
                    field("slice", "tuple").has(
                        attach_wrapped("elts", s2, c2, True),
                        attach_wrapped("elts", s1, os1.has(ov1), True).first(),
                    ),
                ).emit(c2)
            )
            (os2, ov2, ob2) = make_opt_leaf("elts", s2, True)
            c1 = make_leaf("elts", s1, True, "constant", text = "None", start = lt(os2.start))
            arms.append(
                select.ast("subscript").has(
                    field("value", ["name", "attribute"], qualified_name = UNION_NAMES).first(),
                    field("slice", "tuple").has(
                        attach_wrapped("elts", s2, ob2, True),
                        attach_wrapped("elts", s1, c1, True).first(),
                    ),
                ).emit(ov2)
            )
            (os2b, ov2b, ob2b) = make_opt_leaf("elts", s2, True)
            ov1b = field("value", ["name", "attribute"], qualified_name = OPT_NAMES).first()
            os1b = make_leaf("elts", s1, True, "subscript", start = lt(os2b.start))
            arms.append(
                select.ast("subscript").has(
                    field("value", ["name", "attribute"], qualified_name = UNION_NAMES).first(),
                    field("slice", "tuple").has(
                        attach_wrapped("elts", s2, ob2b, True),
                        attach_wrapped("elts", s1, os1b.has(ov1b), True).first(),
                    ),
                ).emit(ov2b)
            )
    return arms

def unless_arms():
    shallow = [(), (1,), (2,)]
    excls = [
        select.ast("bin-op", op = "|"),
        select.ast("subscript").has(field("value", ["name", "attribute"], qualified_name = UNION_OR_OPT).first()),
        select.ast("tuple").has(parent("subscript").has(field("value", ["name", "attribute"], qualified_name = UNION_NAMES).first())),
    ]
    # Non-type-context bin-op |
    for s2 in shallow:
        m2 = make_leaf("right", s2, True)
        excls.append(
            select.ast("bin-op", op = "|").has(attach_wrapped("right", s2, m2, True)).no(
                ancestor("ann-assign").has(field("annotation")),
                ancestor("arg").has(field("annotation")),
                ancestor(["function-def", "async-function-def"]).has(field("returns")),
                ancestor("type-alias"),
                ancestor(["type-var", "type-var-tuple", "param-spec"]),
                ancestor("subscript").has(field("value", ["name", "attribute"], qualified_name = TYPING_SUBSCRIPTS).first()),
                ancestor("call").has(field("func", ["name", "attribute"], qualified_name = TYPE_CALLS)),
            ).emit(m2)
        )
        m2a = make_leaf("right", s2, True)
        excls.append(
            select.ast("assign").has(
                field("targets").has(contains("bin-op", op = "|").has(attach_wrapped("right", s2, m2a, True)))
            ).emit(m2a)
        )
        m2b = make_leaf("right", s2, True)
        meta = field("elts")
        excls.append(
            select.ast("subscript").has(
                field("value", ["name", "attribute"], qualified_name = ["typing.Annotated", "typing_extensions.Annotated"]).first(),
                field("slice", "tuple").has(meta.has(contains("bin-op", op = "|").has(attach_wrapped("right", s2, m2b, True)))),
            ).has(meta.field_index.is_(ge(1))).emit(m2b)
        )
        m2b2 = make_leaf("right", s2, True)
        meta2 = field("elts", "bin-op", op = "|")
        excls.append(
            select.ast("subscript").has(
                field("value", ["name", "attribute"], qualified_name = ["typing.Annotated", "typing_extensions.Annotated"]).first(),
                field("slice", "tuple").has(meta2.has(attach_wrapped("right", s2, m2b2, True))),
            ).has(meta2.field_index.is_(ge(1))).emit(m2b2)
        )
        m2c = make_leaf("right", s2, True)
        excls.append(
            select.ast("call").has(
                child("call-arguments").has(contains("bin-op", op = "|").has(attach_wrapped("right", s2, m2c, True)))
            ).no(
                field("func", ["name", "attribute"], qualified_name = TYPE_CALLS),
                field("func", ["name", "attribute"], qualified_name = "builtins.bool"),
            ).emit(m2c)
        )
        m2d = make_leaf("right", s2, True)
        excls.append(
            select.ast("subscript").has(
                field("value", ["name", "attribute"], qualified_name = ["typing.TypedDict", "typing_extensions.TypedDict"]).first(),
                field("slice", "bin-op", op = "|").has(attach_wrapped("right", s2, m2d, True)),
            ).emit(m2d)
        )

    def contains_or_self_field(f_name):
        m_dir = field(f_name)
        m_sub = contains("*")
        return [(m_dir, m_dir), (field(f_name).has(m_sub), m_sub)]

    for (br, m2) in contains_or_self_field("value"):
        excls.append(
            select.ast("call").has(
                field("func", ["name", "attribute"], qualified_name = "builtins.bool"),
                child("call-arguments").has(child("keyword").has(br)),
            ).emit(m2)
        )
    for (br, m2) in contains_or_self_field("value"):
        excls.append(
            select.ast("call").has(
                field("func", ["name", "attribute"], qualified_name = ["typing.TypeVar", "typing_extensions.TypeVar"]),
                child("call-arguments").has(
                    child("keyword").has(field("arg", "identifier", text = not_(["bound", "default"])), br)
                ),
            ).emit(m2)
        )
    for (br, m2) in contains_or_self_field("value"):
        excls.append(
            select.ast("call").has(
                field("func", ["name", "attribute"], qualified_name = ["typing.TypeVar", "typing_extensions.TypeVar"]),
                child("call-arguments").has(
                    child("keyword").has(field("arg", "identifier", text = "name")).first(),
                    child("starred").has(br),
                ),
            ).emit(m2)
        )
    for (br, m2) in contains_or_self_field("value"):
        excls.append(
            select.ast("call").has(
                field(
                    "func",
                    ["name", "attribute"],
                    qualified_name = [
                        "mypy_extensions.Arg",
                        "mypy_extensions.DefaultArg",
                        "mypy_extensions.NamedArg",
                        "mypy_extensions.DefaultNamedArg",
                        "mypy_extensions.VarArg",
                        "mypy_extensions.KwArg",
                    ],
                ),
                child("call-arguments").has(
                    child("keyword").has(field("arg", "identifier", text = "name"), br)
                ),
            ).emit(m2)
        )
    for (br, m2) in contains_or_self_field("value"):
        excls.append(
            select.ast("call").has(
                field("func", ["name", "attribute"], qualified_name = ["typing.cast", "typing_extensions.cast"]),
                child("call-arguments").has(child("keyword").has(br).no(field("arg", "identifier"))),
            ).emit(m2)
        )
    a_self = child(not_("keyword"))
    excls.append(
        select.ast("call").has(
            field("func", ["name", "attribute"], qualified_name = ["typing.cast", "typing_extensions.cast"]),
            child("call-arguments").has(a_self),
        ).has(a_self.field_index.is_(ge(1))).emit(a_self)
    )
    a_wrap = child(not_("keyword"))
    m2_cast = contains("*")
    excls.append(
        select.ast("call").has(
            field("func", ["name", "attribute"], qualified_name = ["typing.cast", "typing_extensions.cast"]),
            child("call-arguments").has(a_wrap.has(m2_cast)),
        ).has(a_wrap.field_index.is_(ge(1))).emit(m2_cast)
    )
    for (br, m2) in contains_or_self_field("keys"):
        excls.append(
            select.ast("subscript").has(
                field("value", ["name", "attribute"], qualified_name = ["typing.TypedDict", "typing_extensions.TypedDict"]).first(),
                field("slice", "dict").has(br),
            ).emit(m2)
        )
    for (br, m2) in contains_or_self_field("values"):
        excls.append(
            select.ast("subscript").has(
                field("value", ["name", "attribute"], qualified_name = ["typing.TypedDict", "typing_extensions.TypedDict"]).first(),
                field("slice", "dict").has(br).no(field("keys")),
            ).emit(m2)
        )
    for (br, m2) in contains_or_self_field("keys"):
        excls.append(
            select.ast("call").has(
                field("func", ["name", "attribute"], qualified_name = ["typing.TypedDict", "typing_extensions.TypedDict"]),
                child("call-arguments").has(child("dict").has(br)),
            ).emit(m2)
        )
    fnm_self = field("elts")
    excls.append(
        select.ast("call").has(
            field("func", ["name", "attribute"], qualified_name = ["typing.NamedTuple", "typing_extensions.NamedTuple"]),
            child("call-arguments").has(child(["list", "tuple"]).has(field("elts", "tuple").has(fnm_self))),
        ).has(fnm_self.field_index.is_(0)).emit(fnm_self)
    )
    fnm_wrap = field("elts")
    m2_nt = contains("*")
    excls.append(
        select.ast("call").has(
            field("func", ["name", "attribute"], qualified_name = ["typing.NamedTuple", "typing_extensions.NamedTuple"]),
            child("call-arguments").has(child(["list", "tuple"]).has(field("elts", "tuple").has(fnm_wrap.has(m2_nt)))),
        ).has(fnm_wrap.field_index.is_(0)).emit(m2_nt)
    )
    for (br, m2) in contains_or_self_field("values"):
        excls.append(
            select.ast("call").has(
                field("func", ["name", "attribute"], qualified_name = ["typing.NamedTuple", "typing_extensions.NamedTuple"]),
                child("call-arguments").has(child("dict").has(br).no(field("keys"))),
            ).emit(m2)
        )
        excls.append(
            select.ast("call").has(
                field("func", ["name", "attribute"], qualified_name = ["typing.NamedTuple", "typing_extensions.NamedTuple"]),
                child("call-arguments").has(child("keyword").no(field("arg", "identifier")).has(field("value", "dict").has(br).no(field("keys")))),
            ).emit(m2)
        )
    return excls

QUERY = query(
    pipe_dup_arms() + union_dup_arms() + opt_none_arms(),
    unless = unless_arms(),
    suppress = suppress(["PYI016"]),
)
