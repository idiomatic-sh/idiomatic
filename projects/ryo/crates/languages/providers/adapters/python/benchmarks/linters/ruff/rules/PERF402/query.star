load("python/ruff/noqa-directives.star", "suppress")

LIST_TYPES = [
    "builtins.list", "typing.List", "typing_extensions.List", "_typeshed.List",
    "typing.MutableSequence", "typing_extensions.MutableSequence",
    "collections.abc.MutableSequence", "_typeshed.MutableSequence",
]
BODY_OWNERS = [
    "module", "function-def", "async-function-def", "class-def", "if", "for",
    "async-for", "while", "with", "async-with", "try", "except-handler",
    "match-case", "elif-else-clause",
]

def append_arm(decl_branch, check_no_writes = True, extra_conds = None):
    v_lt = field("target", "name")
    c = field("value", "call")
    recv = field("value", "name")
    av = child("name")
    base = select.ast("for").has(
        v_lt,
        field("body", "expr").has(
            c.has(
                field("func", "attribute").has(recv.has(decl_branch).first(), field("attr", "identifier", text = ["append", "insert"])),
                child("call-arguments").has(av.no(before(not_("keyword"))).first()).no(child("keyword")).first(),
            ).first(),
        ).first(),
    ).no(field("orelse")).count(field("body"), 1).has(av.field_index.is_(0), av.binding_id.is_(v_lt.binding_id), recv.binding_id.is_(not_(v_lt.binding_id)))
    if check_no_writes:
        base = base.has(recv.binding_writes.is_(0))
    if extra_conds != None:
        base = base.has(*extra_conds)
    return base.emit(c)

def arm2():
    d = declaration("name")
    lv = field("elts", ["list", "list-comp"])
    return append_arm(
        d.has(parent(["tuple", "list"]).has(parent("assign").has(field("value", ["tuple", "list", "set"]).has(lv).first()))),
        extra_conds = [d.field_index.is_(lv.field_index)],
    )

def arm3():
    d = declaration("name")
    inner_t = parent(["tuple", "list"])
    inner_v = field("elts", ["tuple", "list"])
    lv = field("elts", ["list", "list-comp"])
    return append_arm(
        d.has(inner_t.has(parent(["tuple", "list"]).has(parent("assign").has(field("value", ["tuple", "list"]).has(inner_v.has(lv)).first())))),
        extra_conds = [inner_t.field_index.is_(inner_v.field_index), d.field_index.is_(lv.field_index)],
    )

def arm8():
    c = field("value", "call")
    t2 = declaration("name")
    asg = parent("assign")
    return select.ast(BODY_OWNERS).has(
        contains("for").has(
            field("target", "name"),
            field("body", "expr").has(
                c.has(field("func", "attribute").has(field("value", "name").has(t2.has(asg)).first(), field("attr", "identifier", text = ["append", "insert"]))).first(),
            ),
        ).no(field("orelse")).count(field("body"), 1),
        field("body", "ann-assign", start = gt(asg.start), scope_id = asg.scope_id).has(field("target", "name", static_name = t2.static_name)).no(field("value")).first(),
    ).emit(c)

QUERY = query(
    [
        append_arm(declaration("name").has(parent("assign").has(field("value", ["list", "list-comp"]).first()))),
        append_arm(declaration("name").has(parent("assign").has(field("value", "if-exp").has(field("body", ["list", "list-comp"]), field("orelse", ["list", "list-comp"])).first()))),
        arm2(),
        arm3(),
        append_arm(declaration("name").has(parent("assign").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.list")).first()))),
        append_arm(declaration("name").has(parent("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = LIST_TYPES)))),
        append_arm(declaration("name").has(parent("ann-assign").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = LIST_TYPES).first())))),
        append_arm(declaration("arg").has(field("annotation", ["name", "attribute"], qualified_name = LIST_TYPES)), check_no_writes = False),
        append_arm(declaration("arg").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = LIST_TYPES).first())), check_no_writes = False),
    ],
    unless = arm8(),
    suppress = suppress(["PERF402"]),
)
