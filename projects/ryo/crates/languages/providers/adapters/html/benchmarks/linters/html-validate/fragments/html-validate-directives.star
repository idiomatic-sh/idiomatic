DIRECTIVE = r"^\s*\[\s*(?:(?P<next>html-validate-disable-next)|(?P<disable>html-validate-disable(?:-block)?)|(?P<enable>html-validate-enable))(?:\s+(?P<list>[a-zA-Z0-9_/-]+(?:\s*(?:,|\s)\s*[a-zA-Z0-9_/-]+)*))?(?:\s*(?:--|:).*)?\s*\]\s*$"
ENTRY = r"(?:^|[\s,])\s*(?P<name>[a-zA-Z0-9_/-]+)\s*"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
