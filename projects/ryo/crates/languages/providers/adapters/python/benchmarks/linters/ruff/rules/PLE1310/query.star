load("python/ruff/noqa-directives.star", "suppress")

STRIP_METHODS = ["strip", "lstrip", "rstrip"]
BYTES_QNS = ["builtins.bytes", "builtins.bytearray"]

def strip_call(recv_branch, is_bytes, need_no_writes = False, recv_var = None):
    part = "bytes-part" if is_bytes else "string-part"
    arg = child("constant")
    base = select.ast("call").has(
        field("func", "attribute").has(recv_branch, field("attr", "identifier", text = STRIP_METHODS)),
        child("call-arguments").has(arg.has(child(part)).no(before(not_("keyword")))).no(child("keyword")),
    ).has(arg.field_index.is_(0), distinct_matches(arg.string_decoded, r"(?s).").is_(lt(char_len(arg.string_decoded))))
    if need_no_writes:
        base = base.has(recv_var.binding_writes.is_(0))
    return base.emit(arg)

def arm0(is_bytes):
    part = "bytes-part" if is_bytes else "string-part"
    return strip_call(field("value", "constant").has(child(part)).first(), is_bytes)

def arm_assign(is_bytes):
    part = "bytes-part" if is_bytes else "string-part"
    recv = field("value", "name")
    return strip_call(recv.has(declaration("name").has(parent("assign").has(field("value", "constant").has(child(part)).first()))).first(), is_bytes, True, recv)

def arm_ann(is_bytes):
    qns = BYTES_QNS if is_bytes else "builtins.str"
    recv = field("value", "name")
    return strip_call(recv.has(declaration("name").has(parent("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = qns)))).first(), is_bytes, True, recv)

def arm_param(is_bytes):
    qns = BYTES_QNS if is_bytes else "builtins.str"
    recv = field("value", "name")
    return strip_call(recv.has(declaration("arg").has(field("annotation", ["name", "attribute"], qualified_name = qns))).first(), is_bytes, True, recv)

QUERY = query(
    [
        arm0(False),
        arm0(True),
        arm_assign(False),
        arm_assign(True),
        arm_ann(False),
        arm_param(False),
        arm_ann(True),
        arm_param(True),
    ],
    suppress = suppress(["PLE1310"]),
)
