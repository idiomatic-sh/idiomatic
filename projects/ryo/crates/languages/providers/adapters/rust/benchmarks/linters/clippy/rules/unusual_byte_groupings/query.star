def arm0():
    n = select.ast("int-number", matches = r"^0[xob][0-9a-fA-F_]*_[0-9a-fA-F]")
    return n.has(n.text.matches(not_(r"^0x[0-9a-fA-F]{8}(?:_[0-9a-fA-F]{4}){3}_[0-9a-fA-F]{12}(?:_?u128)?$"))).no(ancestor(["attr", "macro-rules", "macro-def"])).has(n.numeric_digits.matches(not_(r"^(?:[0-9a-fA-F](?:_[0-9a-fA-F])+|[0-9a-fA-F]{1,2}(?:_[0-9a-fA-F]{2})+|[0-9a-fA-F]{1,3}(?:_[0-9a-fA-F]{3})+|[0-9a-fA-F]{1,4}(?:_[0-9a-fA-F]{4})+|[0-9a-fA-F]{1,5}(?:_[0-9a-fA-F]{5})+|[0-9a-fA-F]{1,6}(?:_[0-9a-fA-F]{6})+|[0-9a-fA-F]{1,7}(?:_[0-9a-fA-F]{7})+|[0-9a-fA-F]{1,8}(?:_[0-9a-fA-F]{8})+)_*$")))

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::unusual_byte_groupings,clippy::style,clippy::all"),
)
