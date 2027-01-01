load("python/ruff/noqa-directives.star", "suppress")

BLIND_EXCS = ["builtins.Exception", "builtins.BaseException"]
LOG_EXC_QNS = ["logging.exception", "flask.current_app.logger.exception"]
LOG_METHOD_QNS = [
    "logging.debug", "logging.info", "logging.warn", "logging.warning",
    "logging.error", "logging.critical", "logging.log", "logging.exception",
]
LOG_METHOD_NAMES = ["debug", "info", "warn", "warning", "error", "critical", "log", "exception"]
EMPTY_CTORS = ["list", "tuple", "set", "dict", "frozenset", "str", "bytes", "bytearray", "int", "float", "complex", "bool"]
SEQ_CTORS = ["list", "tuple", "set", "dict", "frozenset"]
BODY_OUT = ["except-handler", "try", "try-star", "function-def", "async-function-def", "class-def"]
LOG_RE = r"^(?i:.*log.*|.*logger.*)$"

def exc_target(in_tuple):
    if in_tuple:
        e = contains(["name", "attribute"], qualified_name = BLIND_EXCS)
        return e, field("type", "tuple").has(e.first())
    e = field("type", ["name", "attribute"], qualified_name = BLIND_EXCS)
    return e, e

def in_body(direct, stmt_kind, inner):
    if direct:
        return field("body", stmt_kind).has(inner)
    return field("body", not_(BODY_OUT)).has(contains(stmt_kind, outside = BODY_OUT).has(inner))

def arm0():
    e, tb = exc_target(False)
    return select.ast("except-handler").has(tb).emit(e)

def arm1():
    e, tb = exc_target(True)
    return select.ast("except-handler").has(tb).emit(e)

def unless_bare_raise(in_tuple, direct):
    e, tb = exc_target(in_tuple)
    b = field("body", "raise").no(field("exc"), field("cause")) if direct else field("body", not_(BODY_OUT)).has(contains("raise", outside = BODY_OUT).no(field("exc"), field("cause")))
    return select.ast("except-handler").has(tb, b).emit(e)

def unless_reraise_name(in_tuple, direct):
    e, tb = exc_target(in_tuple)
    hn = field("name", "identifier")
    return select.ast("except-handler").has(tb, hn, in_body(direct, "raise", field("exc", "name", static_name = hn.static_name))).emit(e)

def unless_raise_cause(direct):
    e, tb = exc_target(False)
    hn = field("name", "identifier")
    r = field("cause", "name")
    return select.ast("except-handler").has(tb, hn, in_body(direct, "raise", r)).has(r.static_name.is_(hn.static_name)).emit(e)

def unless_log_exc_qn(in_tuple, direct):
    e, tb = exc_target(in_tuple)
    call_b = field("value", "call").has(field("func", ["name", "attribute"], qualified_name = LOG_EXC_QNS))
    return select.ast("except-handler").has(tb, in_body(direct, "expr", call_b)).emit(e)

def unless_getlogger():
    e, tb = exc_target(False)
    lf = field("func", ["name", "attribute"], qualified_name = ["logging.getLogger", "logging.Logger"])
    return select.ast("except-handler").has(
        tb,
        field("body", "expr").has(field("value", "call").has(field("func", "attribute").has(field("value", "call").has(lf), field("attr", "identifier", static_name = "exception")))),
    ).emit(e)

def unless_log_recv(in_tuple, direct, mode):
    e, tb = exc_target(in_tuple)
    if mode == 0:
        recv = field("value", "name", binding_state = "unbound")
    elif mode == 1:
        recv = field("value", "name", binding_kind = not_("import"))
    else:
        recv = field("value", "name", binding_state = "alternative-declarations")
    call_b = field("value", "call").has(field("func", "attribute").has(recv.has(recv.static_name.matches(LOG_RE)), field("attr", "identifier", static_name = "exception")))
    return select.ast("except-handler").has(tb, in_body(direct, "expr", call_b)).emit(e)

def unless_attr_log_recv(mode):
    e, tb = exc_target(False)
    recv = field("value", "attribute")
    root = field("value", "name")
    base = select.ast("except-handler").has(
        tb,
        field("body", "expr").has(field("value", "call").has(field("func", "attribute").has(recv.has(root), field("attr", "identifier", static_name = "exception")))),
    ).has(recv.static_name.matches(LOG_RE))
    if mode == 0:
        return base.has(root.binding_state.is_("unbound")).emit(e)
    elif mode == 1:
        return base.has(root.binding_kind.is_(not_("import"))).emit(e)
    return base.has(root.binding_state.is_("alternative-declarations")).emit(e)

def log_func(by_qn):
    if by_qn:
        return field("func", ["name", "attribute"], qualified_name = LOG_METHOD_QNS)
    return field("func", ["name", "attribute"], static_name = LOG_METHOD_NAMES)

def exc_info_kw(val_branch):
    return child("call-arguments").has(child("keyword").has(field("arg", "identifier", static_name = "exc_info"), val_branch))

def unless_exc_info(in_tuple, by_qn, val_branch):
    e, tb = exc_target(in_tuple)
    return select.ast("except-handler").has(
        tb,
        field("body", "expr").has(field("value", "call").has(log_func(by_qn), exc_info_kw(val_branch))),
    ).emit(e)

def exc_info_val_branches():
    return [
        field("value", not_(["constant", "list", "tuple", "set", "dict", "call", "joined-str"])),
        field("value", ["list", "tuple", "set"]).has(field("elts")),
        field("value", "dict").has(field("values")),
        field("value", "constant", text = "True"),
        field("value", "joined-str").has(contains("constant", text = not_("")).no(parent("formatted-value"))),
        field("value", "joined-str").has(contains("formatted-value").has(child(["exclamation", "colon", "equal"]))),
        field("value", "joined-str").has(contains("formatted-value").has(field("value", not_(["constant", "joined-str"])))),
        field("value", "joined-str").has(contains("formatted-value").has(field("value", "constant").has(child("bytes-part")))),
        field("value", "call").has(field("func", not_("name"))),
        field("value", "call").has(field("func", "name", binding_state = "builtin", static_name = SEQ_CTORS), child("call-arguments").has(child(not_(["constant", "list", "tuple", "set", "dict", "call"])))),
        field("value", "call").has(field("func", "name", binding_state = "builtin", static_name = SEQ_CTORS), child("call-arguments").has(child("constant").no(child("string-part"), child("bytes-part")))),
    ]

def unless_exc_info_num(by_qn, is_float):
    e, tb = exc_target(False)
    v = field("value", "constant")
    base = select.ast("except-handler").has(tb, field("body", "expr").has(field("value", "call").has(log_func(by_qn), exc_info_kw(v))))
    if is_float:
        return base.has(v.numeric_float.is_(1), v.numeric_order.is_(not_("i100000000000000000000000000000000"))).emit(e)
    return base.has(v.numeric_float.is_(0), v.numeric_value.is_(not_(0))).emit(e)

def unless_exc_info_str(by_qn):
    e, tb = exc_target(False)
    v = field("value", "constant")
    return select.ast("except-handler").has(
        tb,
        field("body", "expr").has(field("value", "call").has(log_func(by_qn), exc_info_kw(v.has(child(["string-part", "bytes-part"]))))),
    ).has(v.string_decoded.is_(not_(""))).emit(e)

def unless_exc_info_fstr(by_qn):
    e, tb = exc_target(False)
    c = field("value", "constant")
    return select.ast("except-handler").has(
        tb,
        field("body", "expr").has(field("value", "call").has(log_func(by_qn), exc_info_kw(field("value", "joined-str").has(contains("formatted-value").has(c.has(child("string-part"))))))),
    ).has(c.string_decoded.is_(not_(""))).emit(e)

def unless_exc_info_call(by_qn, check_builtin):
    e, tb = exc_target(False)
    cf = field("func", "name")
    base = select.ast("except-handler").has(
        tb,
        field("body", "expr").has(field("value", "call").has(log_func(by_qn), exc_info_kw(field("value", "call").has(cf)))),
    )
    if check_builtin:
        return base.has(cf.binding_state.is_(not_("builtin"))).emit(e)
    return base.has(cf.static_name.is_(not_(EMPTY_CTORS))).emit(e)

QUERY = query(
    [arm0(), arm1()],
    unless = (
        [unless_bare_raise(t, d) for t in [False, True] for d in [True, False]]
        + [unless_reraise_name(t, d) for t in [False, True] for d in [True, False]]
        + [unless_raise_cause(True), unless_raise_cause(False)]
        + [unless_log_exc_qn(t, d) for t in [False, True] for d in [True, False]]
        + [unless_getlogger()]
        + [unless_log_recv(t, d, m) for t in [False, True] for m in range(3) for d in [True, False]]
        + [unless_attr_log_recv(m) for m in range(3)]
        + [unless_exc_info(t, q, vb) for t in [False, True] for q in [True, False] for vb in exc_info_val_branches()]
        + [unless_exc_info_num(q, fl) for q in [True, False] for fl in [False, True]]
        + [unless_exc_info_str(q) for q in [True, False]]
        + [unless_exc_info_fstr(q) for q in [True, False]]
        + [unless_exc_info_call(q, b) for q in [True, False] for b in [False, True]]
    ),
    suppress = suppress(["BLE001"]),
)
