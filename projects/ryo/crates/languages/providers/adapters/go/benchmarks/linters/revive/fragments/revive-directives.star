DIRECTIVE = r"^\s*revive:(?:(?P<same>disable-line)|(?P<next>disable-next-line)|(?P<disable>disable)|(?P<enable>enable))(?::(?P<list>[^\s]+))?(?:\s+.*)?$"
ENTRY = r"(?:^|,)\s*(?P<name>[^,\s]+)\s*"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
