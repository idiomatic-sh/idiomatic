load("python/ruff/noqa-directives.star", "suppress")

BODY_OWNERS = [
    "module", "function-def", "async-function-def", "class-def", "if", "for",
    "async-for", "while", "with", "async-with", "try", "try-star",
    "except-handler", "match-case", "elif-else-clause",
]
PROTO_QNS = ["typing.Protocol", "typing_extensions.Protocol"]
ABSTRACT_DECS = ["abc.abstractmethod", "abc.abstractclassmethod", "abc.abstractstaticmethod", "abc.abstractproperty"]
TC_QNS = ["typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"]

def ellipsis_expr():
    return field("body", "expr").has(field("value", "constant", text = "...").first())

def pass_after_ellipsis():
    ell = ellipsis_expr().first()
    p = field("body", "pass", start = gt(ell.start))
    return ell, p

def arm0():
    p = field("body", "pass")
    return select.ast(BODY_OWNERS).has(p).count(field("body"), gt(1)).emit(p)

def arm1():
    p = field("body", "expr")
    return select.ast(BODY_OWNERS).has(p.has(field("value", "constant", text = "...").first())).count(field("body"), gt(1)).emit(p)

def arm2():
    p = field("orelse", "pass")
    return select.ast(["for", "async-for", "while", "try", "try-star"]).has(p).count(field("orelse"), gt(1)).emit(p)

def arm3():
    p = field("orelse", "expr")
    return select.ast(["for", "async-for", "while", "try", "try-star"]).has(p.has(field("value", "constant", text = "...").first())).count(field("orelse"), gt(1)).emit(p)

def arm4():
    p = field("finalbody", "pass")
    return select.ast(["try", "try-star"]).has(p).count(field("finalbody"), gt(1)).emit(p)

def arm5():
    p = field("finalbody", "expr")
    return select.ast(["try", "try-star"]).has(p.has(field("value", "constant", text = "...").first())).count(field("finalbody"), gt(1)).emit(p)

def proto_base(is_sub):
    if is_sub:
        return child("call-arguments").has(child("subscript").has(field("value", ["name", "attribute"], qualified_name = PROTO_QNS, binding_writes = 0).first())).first()
    return child("call-arguments").has(child(["name", "attribute"], qualified_name = PROTO_QNS, binding_writes = 0)).first()

def unless_proto_ellipsis(is_sub):
    p = contains("expr")
    return select.ast("class-def").has(proto_base(is_sub), p.has(field("value", "constant", text = "...").first())).emit(p)

def unless_proto_pass_direct(is_sub):
    ell, p = pass_after_ellipsis()
    return select.ast("class-def").has(proto_base(is_sub), ell, p).emit(p)

def unless_proto_pass_nested(is_sub):
    ell, p = pass_after_ellipsis()
    return select.ast("class-def").has(proto_base(is_sub), contains(BODY_OWNERS).has(ell, p)).emit(p)

def unless_abstract_ellipsis():
    p = contains("expr")
    return select.ast(["function-def", "async-function-def"]).has(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = ABSTRACT_DECS)).first(),
        p.has(field("value", "constant", text = "...").first()),
    ).emit(p)

def unless_abstract_pass_direct():
    ell, p = pass_after_ellipsis()
    return select.ast(["function-def", "async-function-def"]).has(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = ABSTRACT_DECS)).first(),
        ell,
        p,
    ).emit(p)

def unless_abstract_pass_nested():
    ell, p = pass_after_ellipsis()
    return select.ast(["function-def", "async-function-def"]).has(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = ABSTRACT_DECS)).first(),
        contains(BODY_OWNERS).has(ell, p),
    ).emit(p)

def tc_test(by_qn):
    if by_qn:
        return field("test", ["name", "attribute"], qualified_name = TC_QNS)
    return field("test", ["name", "attribute"], static_name = "TYPE_CHECKING")

def unless_tc_ellipsis_direct(by_qn):
    p = field("body", "expr").has(field("value", "constant", text = "...").first())
    return select.ast("if").has(tc_test(by_qn), p).emit(p)

def unless_tc_ellipsis_nested(by_qn):
    p = contains("expr")
    return select.ast("if").has(tc_test(by_qn), field("body").has(p.has(field("value", "constant", text = "...").first()))).emit(p)

def unless_tc_pass_direct(by_qn):
    ell, p = pass_after_ellipsis()
    return select.ast("if").has(tc_test(by_qn), ell, p).emit(p)

def unless_tc_pass_nested(by_qn):
    ell, p = pass_after_ellipsis()
    return select.ast("if").has(tc_test(by_qn), field("body").has(contains(BODY_OWNERS).has(ell, p))).emit(p)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5()],
    unless = [
        unless_proto_ellipsis(False),
        unless_proto_ellipsis(True),
        unless_proto_pass_direct(False),
        unless_proto_pass_direct(True),
        unless_proto_pass_nested(False),
        unless_proto_pass_nested(True),
        unless_abstract_ellipsis(),
        unless_abstract_pass_direct(),
        unless_abstract_pass_nested(),
        unless_tc_ellipsis_direct(False),
        unless_tc_ellipsis_direct(True),
        unless_tc_ellipsis_nested(False),
        unless_tc_ellipsis_nested(True),
        unless_tc_pass_direct(False),
        unless_tc_pass_direct(True),
        unless_tc_pass_nested(False),
        unless_tc_pass_nested(True),
    ],
    suppress = suppress(["PIE790"]),
)
