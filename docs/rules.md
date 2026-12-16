# Business rules

## Tunneler link

- With `[tunneler] host` set, `ds info` (text and `--json`) and the SessionStart context give a command and a link; `tunneler.command` always carries the full instance name.
- The short link `tunneler://ds/<host>/<hash>` is emitted only when the hash is the last segment of the instance name (after the last `-`), holds 4 to 16 lowercase hexadecimal digits, and no other instance of the registry has a name ending with the same segment.
- Otherwise the link is the long form `tunneler://devslot/<host>/<instance>`. There is no setting to choose the form.
- `ds ls --json` does not carry the link.

## The listing

- `capabilities` announces `"instance"` when `--instance` is accepted.
- `--instance <name>` of `ds up`, `ds down`, `ds restart` and `ds logs` is for people and remote clients: a session only acts on its own instance, and the `PreToolUse` hook refuses any `ds` command with `--instance` from an agent.
- `ds ls --json` stays version 1 and only grows: a client ignores the keys and the `capabilities` it does not know.
- `app` is omitted when the checkout has no `run` key, `null` when systemd could not answer, and `stopped` with `since: null` when systemd does not hold the unit (after a reboot).
- `starting` means the unit is active and nothing of it listens on the configured web port yet.
- `sessions` never proves a worktree is free: a session started without the hook or the plugin is seen only through its process, or not at all. The title is the one at the start of the session.
- `ds ls` runs no `git` and no `claude`: the branch is read from `HEAD`, regular files only, 1 KiB at most.

## The app

- The app belongs to the instance, not to the session that started it: it survives the session, and `ds up` from another session finds it running.
- devslot is never resident: the app runs in a systemd user unit, and nothing of devslot stays running once `ds up` returned.
- The tool versions of the app are those of the project's `mise.toml`, through the mise shims, whoever launched it: the `PATH` of the caller never reaches the app.
- The memory ceiling of an app comes from the global config or `devslot.local.toml`, never from `devslot.toml`.
- A removal refused because the worktree is in use never stops the app.
- No app outlives its registry entry: `ds rm`, `ds prune` and a worktree removal stop the unit before they forget the instance, and keep the entry when they cannot.
- A repo works the same with or without devslot: the `run` key is a plain shell command that runs by hand too.
