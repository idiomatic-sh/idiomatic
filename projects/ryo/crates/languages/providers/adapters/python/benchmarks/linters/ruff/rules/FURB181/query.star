load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    ha = field("func", "attribute")
    da = field("func", "attribute")
    hf = field("func", ["name", "attribute"])
    return select.ast("call").has(ha.has(field("value", "call").has(da.has(field("value", "call").has(hf))))).has(ha.static_name.is_("hex"), da.static_name.is_("digest"), hf.qualified_name.is_(["hashlib.md5", "hashlib.sha1", "hashlib.sha224", "hashlib.sha256", "hashlib.sha384", "hashlib.sha512", "hashlib.blake2b", "hashlib.blake2s", "hashlib.sha3_224", "hashlib.sha3_256", "hashlib.sha3_384", "hashlib.sha3_512", "hashlib.shake_128", "hashlib.shake_256"]))

def arm1():
    ha = field("func", "attribute")
    return select.ast("call").has(ha, contains("*", outside = "call").has(parent("call-arguments"))).has(ha.static_name.is_("hex"))

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["FURB181"]),
)
