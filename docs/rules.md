# Business rules

## Tunneler link

- With `[tunneler] host` set, `ds info` (text and `--json`) and the SessionStart context give a command and a link; `tunneler.command` always carries the full instance name.
- The short link `tunneler://ds/<host>/<hash>` is emitted only when the hash is the last segment of the instance name (after the last `-`), holds 4 to 16 lowercase hexadecimal digits, and no other instance of the registry has a name ending with the same segment.
- Otherwise the link is the long form `tunneler://devslot/<host>/<instance>`. There is no setting to choose the form.
- `ds ls --json` does not carry the link.
