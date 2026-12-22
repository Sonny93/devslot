# Specification

Reference of what `ds` does. The user-facing how-to is in the [README](../README.md), [commands](commands.md), [worktrees](worktrees.md), [configuration](configuration.md) and [project setup](project-setup.md) pages. The reasons behind each rule are in [decisions](decisions.md).

## Problem and goals

The tool runs several instances of the same stack on one machine (several projects, or several worktrees of one project) without port or compose project conflicts.

Without it, every checkout publishes the same ports (an app on 3333, Postgres on 5432, Vite HMR on 24678) and shares the same compose project name. Two agents in two worktrees step on each other: same containers, same volume, and a `migration:fresh` wipes the other one's database.

Goals:

- Each checkout gets stable, automatically assigned ports and its own compose project.
- Each instance has its own services and its own data. A Postgres server may be shared, with one database and one role per instance.
- Once the checkout is registered, the services and the app start with the right values, whether or not you go through `ds`.
- Registration happens on its own for agents, through the hooks of the Claude Code plugin.
- `ds rm` brings the checkout back to its base configuration: default ports, nothing written by the tool.
- Agents know how to use the tool through a skill shipped with the plugin.
- All instances on the machine can be listed, as text and as JSON.

## Constraints

1. **A repo works the same with or without the tool.** After a clone, or after a `ds rm`, the project's usual command works with the default ports.
2. **Changes to the project are recommended, never required.** For a service port to be managed, the compose file writes it as `${VAR:-default}`; a hardcoded port stays as it is, with a warning. For a Postgres or mailpit service to use a shared server, it adds a `scale` line (`scale: ${POSTGRES_SCALE:-1}`, `scale: ${MAILPIT_SCALE:-1}`; the variable name is free).
3. **The app runs outside Docker.**
4. **The only writes in the project**: the delimited blocks of `.env` and, for a project with a test database on a shared server, of `.env.test`, plus the creation of those two files when they are missing; and a new `devslot.toml`, created by `ds init` on request. Every write is announced in the output, with the file path.
5. **Integrations are optional.**

Recommended syntax in dev compose files: `127.0.0.1:${DB_PORT:-5432}:5432`. With the default value, the compose file still works on its own.

Out of scope: sharing any service but a Postgres server ([Shared services](rules.md#shared-services)), a resident supervisor (devslot starts the app in a systemd unit and stops it, nothing more; the only resident part is the optional web interface server, `ds ui start`), named URLs through a proxy (a host per instance, `<name>.localhost`, exists since 2026-11-18, opt-in through `[web] port`: see [decisions](decisions.md)), remapping of hardcoded ports, Windows and macOS (the code stays portable, but nothing is tested on them).

## Concepts

- **Checkout**: a folder that holds a working copy of the repo, the main clone or a worktree.
- **Instance**: a checkout registered in the registry, identified by its canonical path. This is the git root of the current folder (`git rev-parse --show-toplevel`, distinct for each worktree), or the current folder outside git.
- **Instance name**: `<repo>-<folder>-<hash>`, where the folder loses the repo name as a prefix (`~/dev/my-links` gives `my-links-3f2a`, `~/dev/my-links.feat-auth` gives `my-links-feat-auth-3f2a`). The repo name comes from the folder of `git rev-parse --git-common-dir`. The name is lowercased and reduced to the characters Compose accepts (`a-z`, `0-9`, `-`, `_`). The hash is the first 4 hex characters of the SHA-256 of the canonical path, lengthened when the name is already used by another path. The name is stored at registration and never recomputed. It is used as `COMPOSE_PROJECT_NAME`.
- **Slot**: a block of consecutive ports. Slot N covers `first_port + size×N` to `+size-1`. An instance has a single slot. Slot 0 is reserved and never assigned.
- **Registry**: a machine-wide file that keeps, for each instance, its path, name, slot, range and the port assigned to each variable.

The compose project name depends on the path, not on the slot, so a slot released and given to another worktree never picks up the old one's volumes.

## Commands

All commands act on the instance of the current folder, except `ls` and `prune`, which cover the machine. Only `up`, `run`, `ensure`, `worktree add` and the `worktree-create` hook register a checkout, assign ports and write the `.env` block. `doctor`, `env` and `info` write nothing; `ls` only forgets the gone instances that leave nothing behind; `down`, `reset`, `rm`, `prune` and `worktree rm` change the Docker state or the registry; `worktree land` changes only git (it fast-forwards the base branch, checked out or not). The effect of each command is in [commands](commands.md) and in `ds <command> --help`, which also lists the exit codes.

`ds` is the program name; every command takes `--color auto|always|never`. `up`, `run` and `ensure` refuse to register when a check finds an error. `ds rm` and `ds prune` ask for confirmation only when stdin and stderr are terminals, and change nothing without a terminal or `--yes`. `ds up` runs `docker compose up -d --wait --wait-timeout 120`, then starts the `run` key of `devslot.toml` through `/bin/sh -c` in a systemd user unit unless `--no-run`: see [commands](commands.md#the-app). `ds worktree rm <name|path>` takes `--yes` and `--force`; `ds worktree add <name>` takes `--from <branch>` and `--base <branch>`; `ds worktree land` takes `--onto <branch>`; `ds hook` is run by the plugin, never by hand.

Exit codes: 0 success, 1 a refusal or an error in the project, 2 the tool itself failed or a usage error. `ds doctor` follows the grep and diff convention: 0 without error (warnings allowed), 1 with at least one error, 2 when the tool fails.

**The `run` key prepares and launches the app, not the services.** It takes a fresh checkout to the ready app (dependencies, migrations, seed, then the server) and can be replayed without losing data. `ds` manages the compose services, so the key must not run `docker compose up` again. To keep your usual command, use `ds run -- <command>` or run it directly once the block is written.

Deleting an instance's data (`ds rm`, `ds reset` without a service, `ds prune`, the worktree removal) never goes through a compose model: containers, volumes and networks are listed by the label `com.docker.compose.project=<name from the registry>` and removed by id or name.

## Port discovery

The tool finds the port variables by reading the compose file and the `.env`.

1. **Compose file**: `[compose] file`, otherwise the first that exists among `dev.compose.yaml`, `dev.compose.yml`, `compose.dev.yaml`, `compose.dev.yml`, `docker-compose.dev.yaml`, `docker-compose.dev.yml`, then the names Docker takes by default (`compose.yaml`, `compose.yml`, `docker-compose.yaml`, `docker-compose.yml`). `ds` passes `-f <chosen file>` (plus the project's `compose.override.*` if present) to the compose commands it runs, and sets `COMPOSE_FILE` in the environment of the processes it launches. It writes `COMPOSE_FILE` into the `.env` block only when no compose file with a Docker default name exists at the checkout root, so a bare `docker compose` run there targets the same file. The block value holds paths relative to the root, joined by `:`.
2. **Service ports, by the sentinel method**:
   1. `docker compose config --variables` lists the variables of the model.
   2. `docker compose config --format json` runs with interpolation, giving each candidate variable a unique sentinel value (a port outside the slot range). A variable is a candidate when its usual value (the compose default, else its value in `.env` without the devslot block, else `.env.example`) is a number or empty.
   3. Each `published` field that contains a sentinel yields a managed variable, with its service and container port.
   The probe runs with a cleared environment, `--env-file /dev/null`, `-p devslot-probe` and a timeout, and the output never relays Compose's stderr or a resolved value.
3. **Hardcoded ports** (`"5432:5432"`) give a warning that suggests `${VAR:-5432}`. They are not managed. Port ranges are not managed either.
4. **App port**: `PORT`, read from `.env`, otherwise `.env.example`, plus the names in `[ports] extra`. Other `*_PORT` variables of the `.env` are left alone: they may point to an external server.
5. **Vite HMR**: `VITE_HMR_PORT` is added when Vite is detected: a recursive walk from the checkout root that honors `.gitignore` (the `ignore` crate) and skips `node_modules` and hidden directories, looking for a `package.json` that lists `vite` and for `vite.config.*`. The variable is allocated even for a standalone dev server, because a custom server may read it outside `vite.config`. Vite uses the HMR port 24678 only in middleware mode (`middlewareMode`); a standalone dev server serves HMR on its own `server.port`. For a middleware-mode config, which has no environment variable for its HMR port, the config reads `VITE_HMR_PORT` with one line (`server.ws.port` from Vite 8, where `server.hmr.port` is deprecated; `server.hmr.port` before). Projects that use `@adonisjs/assembler` need nothing in their Vite config, since it sets the variable for the dev server it starts, from the value it reads in the environment or the `.env` files since 8.6.1 (earlier 8.x releases pick the port themselves).
6. **Reserved and unmanaged names**: a managed port variable name ends in `PORT` (case-insensitive) when it comes from the compose file or from `[ports] extra` of the committed `devslot.toml`. `PATH`, `HOME`, `PWD`, `SHELL`, `USER`, `TMPDIR` and names starting with `LD_`, `DOCKER_`, `COMPOSE_`, `BUILDX_`, `XDG_` or `DEVSLOT_` are never managed.
7. **When one variable has several sources**, the first wins, in this order: `PORT`, `[ports] extra`, `VITE_HMR_PORT`, compose; the compose service and container port are kept when the compose also publishes it.

Example, for an instance in slot 1 of a project with an app, Vite and Postgres:

| Variable | Source | Default | Assigned |
| --- | --- | --- | --- |
| `PORT` | `.env` | 3333 | 20050 |
| `VITE_HMR_PORT` | `package.json` (vite) | 24678 | 20051 |
| `DB_PORT` | compose, service `postgres` | 5432 | 20052 |

## Checks

The same checks serve `ds up`, `ds run`, `ds ensure` and `ds doctor`. An error blocks the command; a warning is displayed without blocking. `ds up` checks the compose it runs; `ds doctor` reviews all the compose files at the root (the 10 detection names plus `*.compose.y(a)ml`, `compose.*.y(a)ml` and `docker-compose.*.y(a)ml`) and also works on an unregistered checkout. Before `up` and the restart of `ds reset`, the isolation checks also run on the model resolved as `up` resolves it. `--json` gives the same list, with the file, service and key at fault.

| Check | Level | Why |
| --- | --- | --- |
| `container_name`: `container_name` on a service | error | Two instances would want the same container name. |
| `explicit_name`: volume or network with an explicit `name:` that does not follow the project, or `external: true` | error | It would be shared between instances. |
| `env_missing`: no `.env`, and the main checkout's `.env` or the `.env.example` to create it from exists but cannot be used | error | `ds` does not replace a source it cannot use. |
| `env_not_ignored`: `.env` not ignored by git | error | The block would end up in a commit. |
| `env_unparsable`, `env_unreadable`: `.env` that cannot be parsed (line number only), or is not a regular file or exceeds 1 MiB | error | The line can hold credentials; a FIFO or a huge file would hang or exhaust the tool. |
| `env_block_malformed`, `env_block_unwritable`: start marker without end marker, more than one block, or a value the block cannot hold (quote, `$`, `\`, line break) | error | Writing would delete user lines or produce a block that dotenv parsers read differently. |
| `compose_unreadable`: the selected dev compose is rejected by Compose | error | Nothing can be probed. |
| `compose_file_missing`: `[compose] file` names a file that does not exist | error | The configured file is not usable. |
| `env_forces_port`: committed `devslot.toml` sets a managed port variable in `[env]` | error | Only `devslot.local.toml` may force a port. |
| `env_key_undeclared`: committed `[env]` key that `.env` and `.env.example` do not declare | error | The committed file may only rebuild values the project already declares. |
| `local_config_tracked`: `devslot.local.toml` tracked by git | error | A machine-local file must stay local. |
| `forced_port_conflict`: a forced port belongs to another instance | error | Two instances would listen on the same port. |
| `forced_port_shared`: another instance forces a port that lies in this instance's slot or that this checkout forces too (`ds doctor` only) | warning | The instances clash if they run together, or this one may be handed that port later. |
| `hardcoded_port`: published port written as a literal (`"5432:5432"`) | warning | Not managed, conflicts with a second instance. |
| `port_range`: published port range | warning | Not managed. |
| `port_variable_unmanaged`: compose port published through a variable whose name does not end in `PORT` | warning | Not managed; rename it to `*_PORT`. |
| `env_file_ports`: a service loads `.env` with `env_file` and receives a managed port variable without pinning it in `environment:` | warning | The container would receive a host-side port. |
| `bind_mount`: bind mount whose resolved source is outside the checkout root | warning | The instances would share the same files. The finding names the service and the position in `volumes`, never the path. |
| `vite_hmr_port`: a Vite config that mentions `middlewareMode` and does not read `VITE_HMR_PORT` | warning | In middleware mode Vite uses HMR port 24678, so all instances would fight over it. A standalone dev server serves HMR on its own `server.port`: no warning. Skipped when `@adonisjs/assembler` is a dependency. |
| `vite_multiple_configs`: two or more Vite configs that read `VITE_HMR_PORT` or mention `middlewareMode` | warning | A single `VITE_HMR_PORT` would be shared. |
| `vite_literal_port`: a literal port in a `vite.config.*` (`port: 3333`, `const X_PORT = 3333`, a `localhost:3334` proxy target), in a `--port <n>` of a `package.json` script of a Vite manifest, or in a root justfile line that runs vite | warning | Every instance would use that port. A config that names a managed variable other than `VITE_HMR_PORT` is skipped. The finding says which variable to read, or to add to `[ports] extra`. |
| `env_test_redefines`: `.env.test` redefines a managed variable | warning | Tests would target other ports than the app. A variable the devslot block of `.env.test` sets is not reported. |
| `env_local_host_port`: a value of `.env` or `.env.example` holds a local host (`localhost`, `127.0.0.1`, `0.0.0.0`, `[::1]`) followed by the default port of a managed variable | warning | It does not follow the assigned port, unless `[env]` rebuilds it. External hosts are ignored. |
| `env_unmanaged_local_port`: a value of `.env` or `.env.example` holds a local host followed by a literal port that no devslot variable manages (not the port of a `[ports] ignore` variable, not an `[env]` key) | warning | The service would be shared or collide between instances. One finding per key, naming the key, the file and the port; it suggests a `*_PORT` in `[ports] extra` and `.env.example`, and rebuilding the key in `[env]`. |
| `web_port_unmanaged`: `[web] port` names a variable that is not a managed web port (unknown, or a service-kind port) | warning | Every url stays on `localhost` and `ds info --json` has no `app_url`. |
| `shared_candidate`: a Postgres or mailpit service that could run on a shared server but lacks the `scale` line, why it cannot be shared, or that the uninterpolated model cannot be read (`ds doctor` only) | info | Nothing changes until the line is there. |
| `shared_port_published`: another compose file publishes the port variable of a shareable service (`ds doctor` only) | warning | That variable then holds the port of the shared server, already taken. |
| `compose_skipped`: a scanned compose file that Compose rejects on its own | warning | Override files and fragments fail alone; they are merged into the dev compose instead. |
| `slot_geometry_changed`: the registered range no longer matches the slot settings | warning | The instance keeps its ports; a change of slot settings does not move it. |
| `session_process_name`: `CLAUDE_PID` is set (a Claude Code session) and the session process is not named `claude`, or none is found (Linux only) | warning | No session lease is written, so a worktree removal by another session will not see this session's worktrees in use. |
| `tunneler_host_invalid`: `[tunneler] host` in the global config is empty, longer than 64 characters, has a character outside `[A-Za-z0-9._-]`, does not start with a letter or a digit, or is not a string | error | Only `ds doctor` fails on it: `ds info` and the SessionStart context say it and leave the Tunneler hint out, every other command ignores it. |
| `worktree_require_ignored`: `devslot.toml`, or a tracked `devslot.local.toml`, sets `[worktrees] require` | warning | Only an untracked `devslot.local.toml` can switch the worktree guard off for a checkout. |
| `worktree_guard`: `[worktrees] require` is set | info | Says whether the guard is active, covers a linked worktree, is switched off locally, or does not cover the checkout. |
| `worktree_guard_registered`: a covered main checkout is registered | info | `ds ensure` leaves its slot and `.env` block as they are and no longer updates them. |
| `compose_missing`: no compose file at the root | info | There is nothing to isolate; the other checks still run. |

**Rule for `env_file`**: block values are host-side ports, so a container that loads `.env` pins its internal ports in `environment:`, which takes precedence over `env_file`:

```yaml
  app:
    env_file:
      - .env
    environment:
      - DB_HOST=postgres
      - DB_PORT=5432
      - PORT=3333
```

**Known limitations.** Dev and a local prod compose share the compose project, so local prod runs on the dev database volume of that checkout (workaround: `-p <name>` in the prod recipe, which takes precedence over `COMPOSE_PROJECT_NAME`). Cookies are not isolated by port: two instances opened on `localhost` with the same cookie name log each other out. An `-f` on the command line takes precedence over `COMPOSE_FILE`.

## Assignment and registry

An instance keeps the same ports as long as it exists.

1. **Lock**: `flock` on `registry.lock`. Two agents started at the same time never take the same slot.
2. **Known instance**: it gets its ports back. A new variable takes the next free port of its range. A variable that has disappeared keeps its port.
3. **Full slot**: a clear error that states the number of ports requested and suggests increasing the slot size.
4. **New instance**: it takes, from slot 1, the smallest slot whose range overlaps no registered range and holds no registered port, and whose ports are all free. A port is free if a `bind` succeeds on `127.0.0.1`, `0.0.0.0`, `::1` and `::`; `EADDRNOTAVAIL` on IPv6 is ignored.
5. **Check before every `up`**: a port used by the instance's own containers is normal. Used by another program, it is an error that names the port.
6. **Atomic write**: temporary file then `rename`, before releasing the lock. A malformed registry (overlapping ranges, shared ports, duplicate paths or names, a port outside its range) is never rewritten.

The registry is TOML, readable by hand, in `~/.local/state/devslot/registry.toml` (`XDG_STATE_HOME`):

```toml
version = 1

[[instance]]
path = "/home/me/dev/my-links.feat-auth"
name = "my-links-feat-auth-3f2a"
slot = 1
host = "my-links-feat-auth-3f2a.localhost"
web_port = "PORT"   # only when [web] port is set
project = "my-links"
worktree = true
range = [20050, 20099]
ports = { PORT = 20050, VITE_HMR_PORT = 20051, DB_PORT = 20052 }
details = { PORT = { kind = "web", default = 3333 }, VITE_HMR_PORT = { kind = "web", default = 24678 }, DB_PORT = { kind = "service", service = "postgres", target = 5432, default = 5432 } }
```

`range` is the block the slot covered when assigned, so an instance keeps its ports after a change of slot size. `details` gives the kind of each port, and for a service port its compose service and container port, so `ds info` and `ds ls` need no Docker call. `default` is the port the variable takes when the app runs without devslot (the `.env.example` or compose value discovery found); it is read leniently like `project`: absent or of the wrong type reads as unknown and never makes the registry malformed, and the next registration fills it. `host` is the instance's `DEVSLOT_HOST`, chosen at registration from the label of the instance name (`_` to `-`, at most 63 characters keeping the hash; `-<slot>`, then `-<slot>-<n>`, appended while another instance has the host) and stored: it is never recomputed. `web_port` is the variable `[web] port` named when the entry was last saved. `project` (the raw repository name) and `worktree` (whether git counts the checkout as a linked worktree) come from one git call at registration, are always written together, and are read leniently: an entry without them, with one missing, of the wrong type or with an empty `project` reads as having no origin (`null` in `ds ls --json`) and never makes the registry malformed; the next registration fills them, and so does `ds ensure` except for non-git checkouts, main checkouts under the `require` guard and checkouts with writing disabled, which wait for the next `ds up` or `ds run`. `services` (a table of the compose services of the dev compose file, `name = { image = "...", build = true }`, published or not) comes from the compose probe registration already runs, with no extra Docker call; an image of more than 255 characters or holding a control or hidden character is not stored, a service with `build:` alone has no `image`, and the key is read leniently like `project`: an entry without it is refreshed by `ds ensure` once, and one that is not a table reads as unknown. An entry without `host` (written by an older version) gets one when it is read and saved at the next registration refresh; an invalid host, or one used by two entries, makes the registry malformed. A top-level `opted_out` list holds the paths of checkouts removed by `ds rm`.

## Environment and the `.env` block

The tool provides the instance values in two ways: it passes them to the process it launches, and it copies them into a delimited block at the end of `.env`. With or without `ds`, everyone reads the same values.

**Variables**, in the order of the block: each port variable, `COMPOSE_PROJECT_NAME`, `COMPOSE_FILE` (only when needed, see Port discovery), `DEVSLOT_INSTANCE`, `DEVSLOT_SLOT`, `DEVSLOT_HOST`, then the built values of `[env]`. `DEVSLOT_INSTANCE` is the instance name, `DEVSLOT_SLOT` its slot number and `DEVSLOT_HOST` its host (`<label>.localhost`, see [Configuration](configuration.md#per-instance-host-and-web-port)), so an app can show which instance it is. Credentials, `APP_KEY` and the rest of the `.env` are never touched.

**`ds` overwrites its own variables.** If the caller's environment already defines one with another value (for example after an `eval $(ds env)` in another checkout), `ds run` replaces it and reports it on stderr. Variables that only go to a file, like the database name of a shared server (see [Test database](#test-database)), are never passed to a process. `ds env` prints only the port variables, `COMPOSE_PROJECT_NAME`, `COMPOSE_FILE`, `DEVSLOT_*` and the `[env]` values of `devslot.local.toml`. To force a value, use `devslot.local.toml`.

**Why this is enough.** Compose takes shell variables before those of `.env`, and `COMPOSE_PROJECT_NAME` takes precedence over the file's `name:`. Adonis gives `process.env` priority over its `.env` files. The block goes in `.env` because `.env.local` is read neither by Compose nor by the tests.

```
# >>> devslot: generated automatically, do not edit by hand >>>
# To go back to the default ports: ds rm
# (also deletes the containers and data of this checkout)
PORT=20050
VITE_HMR_PORT=20051
DB_PORT=20052
COMPOSE_PROJECT_NAME=my-links-feat-auth-3f2a
DEVSLOT_INSTANCE=my-links-feat-auth-3f2a
DEVSLOT_SLOT=1
DEVSLOT_HOST=my-links-feat-auth-3f2a.localhost
# <<< devslot <<<
```

**Write rules**:

- The block is written by `ds up`, `ds run`, `ds ensure` and the `worktree-create` hook, under the registry lock, through a temporary file and `rename`. Only the content between the markers changes. A `.env` that is a symlink or not a regular file is refused. Every write is announced with the file path.
- A missing `.env` is created from the main checkout's `.env` (block stripped, permissions copied; it may be a symlink to a regular file of at most 1 MiB), otherwise from `.env.example` (a symlinked one is refused). When neither exists, `.env` is created with the block only (0600). It is an error when one exists but cannot be used.
- The block is never written into a `.env` that git does not ignore.
- A value is written bare when made of `[A-Za-z0-9_./:@,+=%-]`, single-quoted when it holds no `'`, `$`, `\` or newline, and refused otherwise.
- If a managed variable already exists higher up in the file, the original line is left untouched: Compose, dotenv and the Adonis `EnvParser` keep the last value of a duplicated key, so the block wins.
- A block deleted by hand is rewritten on the next write command. The way out is `ds rm`.
- `ds rm` removes the block, keeps a `.env` that `ds` created, and records the checkout as opted out: `ds ensure` leaves it alone until an explicit `ds up` or `ds run`. `ds prune` also forgets opted-out checkouts whose folder is gone.
- `[write] enabled = false` (global config or `devslot.toml`, the local file wins): `ds` neither creates `.env` nor writes the block, and warns when a block already exists. Commands launched by `ds run` still get the instance values. No service is shared then, since the database name only reaches the project through the block (`ds doctor` says so).

### Test database

A project has a test database when `.env.test`, else `.env.test.example` (of the checkout, else of the main checkout), gives the variable that feeds `POSTGRES_DB` of a shared service another value than `.env`. The file names are not configurable.

- The instance then gets a second database on the same server, `<database>_test`, owned by the same role. The `_test` suffix survives the cut to 63 characters. `ds reset`, `ds shared reset`, `ds rm`, `ds prune` and the removal of a worktree handle both.
- `.env.test` gets its own block, with the same markers and write rules as `.env`: the server port, the credentials and the database variable set to the test database. It wins over the lines above it.
- A missing `.env.test` is created from the main checkout's (block stripped), else from `.env.test.example`. devslot never writes a `.env.test` that git does not ignore, and `ds rm` removes its block.
- The database variable is never passed in a process environment (`ds run`, the app, `ds env`): a process value would win over `.env.test` and send the tests to the development database. The port and the credentials are still passed.
- A file mounted in `/docker-entrypoint-initdb.d` is read, never executed: the service is shared only when the mounted files are `.sql` files of the repository that, comments removed, hold nothing but `CREATE DATABASE <test database>;`. `ds doctor` gives the reason otherwise. Init files given through `configs` or `secrets` are refused.

## Plugin for agents

The repo contains a Claude Code plugin, `devslot`, installed from the marketplace of the repo (`/plugin install devslot@devslot`, see the README). Its parts:

- **A `devslot` skill**, chosen by the model from its description. Its rules: start the services with `ds up --no-run`, read ports and URLs with `ds info --json`, reset data with `ds reset`, never run `ds rm`, `ds prune`, `ds worktree rm` or delete containers or volumes by hand.
- **`ds worktree land` publication.** After the fast-forward it pushes the base (never forced), unless `[land] push = false`, and deletes the worktree's branch on the remote under the conditions listed in [Worktrees](worktrees.md#push-and-remote-branch). Exit codes: 0 the base is pushed, pushing is disabled or there is no remote; 1 a refusal that changed nothing; 2 the tool failed before the fast-forward; 3 the base was not pushed. The contractual output is the last stdout line that starts with `land: ` (`base=`, `branch=`, `remote-branch=`, closed vocabulary). One `Deadline` of about 90 seconds covers every network call.
- **A `finish` skill** (`/devslot:finish`), run only by the user (`disable-model-invocation: true`): invoking it is the go-ahead to land the work with `ds worktree land` (which pushes the base, see [Worktrees](worktrees.md#push-and-remote-branch)) and, only after exit 0 with `base=pushed` or `base=no-remote`, leave with `ExitWorktree` (action `remove`, `discard_changes: true`), which stops the instance and deletes its containers and volumes.
- **A `WorktreeCreate` hook** (`ds hook worktree-create`). It replaces Claude Code's own worktree creation: `git worktree add` in `<[worktrees] root>/<repo>/<name>` (default `~/dev/.worktrees`) on branch `<name>` (reused when it exists, else created from the branch checked out in the main worktree), then registers the checkout when it is in the `[auto]` scope and is a devslot project (a dev compose, or `run`, `[ports] extra` or `[web] port`), and prints the path last on stdout. An existing linked worktree of the same repository at that path is reopened unless git lists it as locked, any other existing target is refused. It runs under a 170 s budget: `git worktree add` gets the remaining budget minus 20 s; an add cut short during the checkout is cleaned up (worktree, and the branch it created), one cut short during `post-checkout` is kept and its path printed; registration is skipped below 20 s left.
- **A `WorktreeRemove` hook** (`ds hook worktree-remove`). It acts only on the root of a linked worktree. It refuses (exit 1, nothing deleted, nothing stopped) when the worktree holds uncommitted changes or commits found nowhere else (counted before stopping and again before `git worktree remove`, under a 150 s budget), or when a process of another session or program runs in the worktree (checking again for up to 10 s first once a `claude` process or another session's lease is among what refuses, since the session being closed can still be exiting), stops the instance's processes, removes the git worktree, deletes the instance's data by label and forgets it, then deletes the branch when it is named like the worktree folder and merged into the main checkout's `HEAD`. `ds worktree rm` runs the same sequence with a preview and confirmation.
- **A `PreToolUse` hook** (matchers `Bash|Monitor` (the Monitor tool runs a shell command too), and `Edit|Write|MultiEdit|NotebookEdit` in a second entry with a 10 s timeout, both `ds hook pre-tool-use`; input up to 32 MiB). For a write tool it only applies the worktree guard (5 s budget, no registration), see [worktrees](worktrees.md#worktree-guard). For Bash it first denies `ds rm`, `ds prune`, `ds worktree rm`, every `ds hook` command and every `ds internal` command (run by systemd), and `ds up`, `ds run`, `ds reset` and `ds restart` when the `cwd` is a main checkout covered by the guard. The guard reads the text of the command, not the shell: it handles separators, wrappers (`sudo`, `env`, `timeout`, `xargs`...), paths ending in `/ds`, quotes and `ds run --`, but a command built at run time gets through, and a quoted string such as `echo "ds rm"` is denied too. It then runs the work of `ds ensure` on the `cwd` of the input (which leaves a covered main checkout alone), so a checkout entered or created mid-session is registered with no action from the agent. It always exits 0: failures become context for the agent. It runs under a 15 s budget (Claude Code kills it after 20 s); running out exits silently and silences the checkout for 15 s, then 30, 60 and 90 s on consecutive exhaustions.
- **A `Stop` hook** (`ds hook stop`, 10 s timeout). In a registered checkout with no description, it blocks the stop once per session (a marker file named after the session id) and asks the agent to run `ds describe`; see [Commands](commands.md#describing-a-worktree). It exits 0 whatever happens.
- **A `SessionStart` hook** (`ds hook session-start`). When the checkout is registered, it adds the output of `ds info` and the agent rules to the context, with no Docker call. When the worktree guard is on for the checkout, it first adds a line about it. When the commit `ds` was built from does not start with the name of the plugin copy Claude Code runs (the last component of `CLAUDE_PLUGIN_ROOT`, 12 hexadecimal characters since the plugin has no version), it adds a line telling the agent to tell the user to run `scripts/install.sh`; it stays silent when either is unknown.

`ds ensure` registers a checkout only when it is in a git repository, inside the `[auto]` scope, not opted out, and is a devslot project (it has a dev compose file, or its configuration declares `run`, `[ports] extra` or `[web] port`). A refused registration is cached by checkout path and a fingerprint of the files that matter, so a refusal is reported once.

## Configuration file

A `devslot.toml` at the repo root, optional, committed or not. A `devslot.local.toml`, ignored by git, overrides it for the machine. Priority order: `devslot.local.toml`, `devslot.toml`, the global config, then the default values. There is no command line option for configuration. [configuration](configuration.md) documents every key.

```toml
# devslot.toml: everything is optional
run = "node ace migration:run && exec node ace serve --hmr"   # prepares then starts the app; ds up runs it in the background

[compose]
file = "dev.compose.yml"       # otherwise detected

[ports]
extra = ["FRONT_PORT"]         # variables to manage in addition to PORT
ignore = ["MAILPIT_PORT"]      # compose variables to leave as they are

[env]
VITE_API_URL = "http://localhost:${PORT}"   # built from the assigned ports

[write]
enabled = true

[land]
push = true                     # false: ds worktree land pushes nothing
```

```toml
# ~/.config/devslot/config.toml (XDG_CONFIG_HOME): everything is optional
[slots]
first_port = 20000
last_port = 29999
size = 50                      # at most 100

[auto]
include = []                   # path globs; empty means everywhere
exclude = []                   # wins over include

[write]
enabled = true

[worktrees]
root = "~/dev/.worktrees"
require = []                   # path globs of the main checkouts agents must not work in; empty means off
require_exclude = []           # wins over require

[tunneler]
host = "vega"                  # SSH alias of this server on your computer; absent means off

[ui]
port = 19999                   # port of the web interface server (127.0.0.1), outside the slot range
```

`[env]` keys match `[A-Za-z_][A-Za-z0-9_]*`, values are strings or integers, and `${NAME}` is replaced by an instance variable (an unknown name is an error; `${DEVSLOT_HOST}` is the instance's host). Reserved names and a denylist of names that make programs run code are refused. The committed `devslot.toml` may only set keys already declared in `.env` or `.env.example`; a managed port may be forced only in `devslot.local.toml`. `ds info` shows where the compose file choice comes from: `devslot.toml`, `devslot.local.toml` or `detected`.

## JSON output

`ds ls --json`, `ds info --json` and `ds doctor --json` are versioned (`"version": 1`). One rule for absent values: a key is omitted when it does not apply (the per-port `service`, `target`, `default`, `url` and `forced`), and is `null` when the value is unknown or not set (`services_running`, `app_url`, `project`, `worktree`). One exception to the `null` half: `tunneler` in `ds info --json` is omitted, never `null`, when it is not configured, invalid, or the instance name is outside its bounds. Absent means the integration is off, and a `null` would make agents mention it. A client ignores the keys it does not know: a later version only adds keys.

`ds ls --json`:

```json
{
  "version": 1,
  "capabilities": ["activity", "app", "describe", "folder", "instance", "kept", "logs", "restart", "services", "sessions", "shared", "ui"],
  "ui": { "state": "running", "port": 19999, "url": "http://localhost:19999" },
  "shared": [
    {
      "name": "devslot-postgres-18",
      "image": "postgres:18",
      "family": "postgres",
      "state": "running",
      "memory_bytes": 73400320,
      "ports": [{ "port": 20000, "target": 5432 }]
    }
  ],
  "kept_worktrees": [
    { "path": "/home/me/dev/.worktrees/my-links/old", "instance": "my-links-old-91c0", "code": "unsaved_work", "reason": "it holds unsaved work", "date": "2026-12-16" }
  ],
  "instances": [
    {
      "name": "my-links-feat-auth-3f2a",
      "project": "my-links",
      "path": "/home/me/dev/my-links.feat-auth",
      "worktree": true,
      "slot": 1,
      "host": "my-links-feat-auth-3f2a.localhost",
      "app_url": "http://my-links-feat-auth-3f2a.localhost:20050",
      "services_running": true,
      "branch": "feat/auth",
      "app": { "state": "running", "since": "2026-12-16T03:33:20Z", "memory_bytes": 38797312 },
      "sessions": [{ "id": "0b6c1a52", "title": "Refonte de l'auth" }],
      "other_listeners": [],
      "ports": [
        { "var": "PORT", "port": 20050, "kind": "web", "default": 3333, "url": "http://my-links-feat-auth-3f2a.localhost:20050" },
        { "var": "VITE_HMR_PORT", "port": 20051, "kind": "web", "url": "http://localhost:20051" },
        { "var": "DB_PORT", "port": 20052, "kind": "service", "service": "postgres", "target": 5432, "default": 5432 },
        { "var": "MAIL_WEB_PORT", "port": 20053, "kind": "service", "service": "mailpit", "target": 8025, "url": "http://localhost:20053" }
      ],
      "services": [
        { "name": "postgres", "image": "postgres:18", "build": false, "running": true },
        { "name": "mailpit", "image": "axllent/mailpit:v1.28", "build": false, "running": true }
      ],
      "last_activity": "2026-12-16T03:33:20Z",
      "tunneler": { "command": "tunneler devslot vega my-links-feat-auth-3f2a", "url": "tunneler://ds/vega/3f2a" }
    }
  ]
}
```

`shared` lists the shared servers of the machine: `name` (the key that joins `ports[].shared.server`, never split), `image`, `family`, `state` (`running`, `stopped`, `missing`, or `null` when Docker could not answer), `memory_bytes` (`null` unless the server runs and its memory is readable) and `ports` (`port` on `127.0.0.1`, the container `target`, and `url` for the port that serves a web page: mailpit has two entries, SMTP 1025 and the web inbox 8025). A compose service that a shared server replaced is not listed in the `services` of the instance. An instance port that moved to a server keeps its `var`, gives the server port as `port`, and gains `shared` (`server`; `database` for a database server, absent for a mail catcher; `test_database` when the project has one; `ds info --json` gives the same object); the role and the passwords are never printed. A client ignores keys it does not know. `project` is the raw repository name (the folder name outside git): the same for every worktree of a repository and not unique across repositories, so a client must not key on it. `worktree` is `true` for a linked git worktree, `false` for the main checkout or outside git, and `null` when the entry predates the field. Both are stored in the registry at registration, so `ds ls` runs no git. `app_url` is the one of `ds info --json`, `null` without `[web] port`. `services_running` is `null` when Docker could not tell. A web port has a `url`, and so does a service port whose image is of a known family and whose `target` serves a web page (a table in code, shared with shared services: `mailpit` 8025; the family is the last segment of the image repository without its tag, `axllent/mailpit:v1.28` is `mailpit`); its `kind` stays `service`. `port` is the effective port: the one allocated in the slot, or the value `devslot.local.toml` forces for that variable when it is canonical (1 to 65535, no sign or leading zero). `default` is the port the variable takes when the app runs without devslot, for example `3333` for the web port: the one to register with an OAuth provider, since the port of a slot changes per checkout. It is omitted when unknown, which includes an instance registered before the key existed until its next registration. `"forced": true` marks a forced port, absent otherwise; it lies outside the slot `range` and may be shared with another instance, so a consumer must not key on the port alone. `ds ls` reads only the `devslot.local.toml` of each instance, and lists the allocated ports when that file is missing or malformed.

`capabilities` lists what this `ds` offers (`activity`: the `last_activity` field; `folder`: the `folder` field of an instance, `present` or `missing` (`missing` only when the system says nothing is at the path); `describe`: the `description` (a string or `null`) and `ticket` (`{ "url": "https://app.notion.com/p/...", "host": "app.notion.com" }` or `null`) fields of an instance, written by `ds describe`; `kept`: the root `kept_worktrees` key; `services`: the `services` field; `app`: the `app` field and the background app; `instance`: `--instance <name>` on `up`, `down`, `restart` and `logs`; `logs`; `restart`; `sessions`: the `sessions` and `other_listeners` fields; `shared`: the `shared` objects above and the `shared` key of a port; `ui`: the root `ui` key, `state` being `running`, `stopped`, or `null` when systemd could not answer); a client ignores the ones it does not know. `branch` is the short branch name from `HEAD` (a linked worktree is followed through its `.git` file), `null` when detached, unreadable or outside git; devslot reads regular files of at most 1 KiB and never runs `git` for it. `app` is omitted when the checkout has no `run` key, and `null` when systemd could not answer within 2 s. Otherwise `state` is `running`, `starting` (the unit is active and, with `[web] port`, nothing of it listens on the web port yet), `stopping`, `stopped` (inactive, or a unit systemd does not hold, as after a reboot) or `failed`; `since` is the RFC 3339 UTC date of the last state change (`null` when the unit is not loaded); `memory_bytes` is present for `running`, `starting` and `stopping`; `failure` (`exit-code`, `signal`, `oom-kill`, `timeout`, `core-dump`, `other`) only for `failed`, with `exit_status` for `exit-code`. `sessions` lists at most 20 live Claude Code sessions in the checkout as `{id, title}` (`null` when unknown), from the worktree leases, the records the `SessionStart` hook writes and the `claude` processes whose working directory is in the checkout; `title` is the name given with `--name` or `/rename` as it was when the session started, so an empty list proves nothing about the worktree being free. `other_listeners` lists at most 20 processes of the same user, `{port, pid, comm}`, that listen on a port of the instance without belonging to its app unit. `ds ls` asks systemd once for all the units and reads `/proc` once for all the instances.

`services` lists every compose service of the instance, published or not, with `name` (the key that joins `ports[].service`), `image` (always present, `null` when unknown: a service with `build:` alone, or an entry registered before devslot stored images), `build` (`true` for a service built locally) and `running` (`null` when Docker could not tell; otherwise whether the one `docker ps` call of `ds ls`, whose format carries the compose service label, saw a container of the service). The key is absent for an entry not yet refreshed by `ds ensure`, `[]` when the compose file has no service, and a service a shared server replaces is not listed. `last_activity` is an RFC 3339 UTC date, `null` when no file is readable: the most recent modification date among the git index of the checkout, its `logs/HEAD` (both in the git folder of the worktree) and the session leases of the worktree, read with `stat` on regular files only and never through `git`. An edit that runs no git command and no `ds` command is not seen, and an editor or a git integration that refreshes the index moves the date forward. `tunneler` is the object of `ds info --json`, omitted without a valid `[tunneler] host`.

`kept_worktrees` lists the worktrees Claude Code asked to remove that are still there: `path`, `instance` (the instance registered at that path, `null` when none), `code`, `reason` (a few English words, for display) and `date`. `code` comes from a closed list: `main_checkout`, `locked`, `process`, `session`, `uncommitted_changes`, `unreachable_commits`, `unsaved_work`, `unexamined`, `changed`, `busy`, `git_failed`, `app_not_stopped`, `other` (an entry written before the codes, or by a newer version); a client reads a code it does not know as `other`. `ds ls` runs one `docker ps`, and no `git` or `claude`; for a gone instance that shows no data it also runs one `docker volume ls`, then looks for its app unit and the processes devslot launched for it, and forgets it, saying so on stderr, when nothing is left of it (see [rules](rules.md#the-listing)).

`ds info --json` of a registered checkout has `version`, `registered: true`, `name`, `project` and `worktree` (as in `ds ls --json`), `path`, `slot`, `host`, `app_url` (`http://<host>:<port>` when `[web] port` names a managed web port, `null` otherwise), `range` (`[first, last]`), `compose_file`, `compose_file_origin`, `ports` (same shape as above, with the same `url` rule for the ports of a known web image), `services` (`running`, `stopped`, `none` or `unknown`) and, only when `[tunneler] host` is valid in the global config, `tunneler` (`{"command": "tunneler devslot <host> <instance>", "url": "tunneler://ds/<host>/<hash>"}`; `url` is `tunneler://devslot/<host>/<instance>`, both segments percent-encoded, when the hash is not unique in the registry or the name has none, see [Configuration](configuration.md#open-an-instance-from-your-computer-tunneler)). `ds ls --json` carries the same `tunneler` object per instance. An unregistered checkout gives `version`, `registered: false`, `path` and `opted_out`.

`ds worktree rm --json` (version 1) writes one object. The preview (`--dry-run`, exit 0 even when nothing can be removed):

```json
{
  "version": 1,
  "path": "/home/me/dev/.worktrees/my-links/feat-auth",
  "instance": "my-links-feat-auth-3f2a",
  "branch": { "name": "feat-auth", "will_be_deleted": false },
  "removable": false,
  "blockers": [
    { "code": "uncommitted_changes", "count": 3 },
    { "code": "unreachable_commits", "count": 1 },
    { "code": "session", "id": "0b6c1a52", "title": "Refonte de l'auth" },
    { "code": "process", "pid": 4242, "comm": "nvim" },
    { "code": "locked" },
    { "code": "main_checkout" }
  ],
  "digest": "9f2c4a1b7e3d0c55",
  "will_stop": [{ "pid": 4100, "comm": "node" }],
  "left_running": [],
  "deletes_ignored_files": true,
  "shared_databases": [{ "server": "devslot-postgres-18", "database": "my_links_feat_auth_3f2a" }],
  "kept": { "code": "unsaved_work", "date": "2026-12-16" }
}
```

`removable` is `true` exactly when `blockers` is empty. The `code` of a blocker is a word of the `kept_worktrees` vocabulary of `ds ls --json`; the blockers come in the order above, `unexamined` last (a count git could not make, or that ran out of its budget: never read as zero). `instance` and `kept` are `null` when there is none, `branch` is `null` on a detached `HEAD`, and `session` has `null` for an `id` or `title` devslot does not know. `digest` is 16 hexadecimal characters computed from the identity of the folder (path, inode, git folder), the branch and its fate, `will_stop` and `shared_databases`; `--expect <digest>` refuses with `changed` when it differs. `shared_databases` is empty in v1 for a worktree that exists. `--expect` is compared before the blockers, so a worktree that changed reads as `changed`.

An instance whose folder is gone gives the same object with `folder: "missing"` (`"present"` otherwise), `branch: null`, in `will_stop` the processes devslot launched for it that still run (their `DEVSLOT_RUN` names the instance, wherever they are), in `left_running` the other processes still in the deleted folder, `deletes_ignored_files: false`, `kept: null`, the `shared_databases` of its entry, and `remains`: `{"containers":[],"volumes":[],"app":"running"|"stopped"|"failed"|null}`. Its blockers are `session`, `process` (one per process of `left_running`) and `unexamined` (Docker or systemd did not answer, `remains` is then absent). Its digest covers the path, name, folder state, `remains`, `will_stop` and `shared_databases`. A client must show `remains` and `will_stop` before it confirms.

A leftover asked with `--id` gives the same object with `folder: "present"`, `branch: null`, `kept: null`, `instance` the instance registered at that path (`null` when none, and `remains` is then absent), `left_running` the programs that run in the folder, and `deletes_ignored_files` `true` when it holds a file. `empty_folders`, the number of folders `rmdir` removes, is present only for a leftover without any file. Its blockers are `holds_files` (with `count`), `nested_repository`, `mount_point` and `foreign_owner` (with `path`), `holds_instance` (with `name`), `session`, `process` and `unexamined`. An identifier that names a worktree gives the object of that worktree.

With `--yes`, the worktree is examined again, and the result is one of: `{"version":1,"outcome":"removed","path":"...","branch":"deleted"|"kept","warnings":[]}` (exit 0); `{"version":1,"outcome":"refused","code":"...","message":"...","blockers":[...]}` (exit 1; `code` is the first blocker, or `changed`, `busy`, `git_failed`, `app_not_stopped`); `{"version":1,"outcome":"failed","message":"..."}` (exit 2). `branch` in a removal says what the preview announced, and the warnings of the removal go to stderr (`warnings` stays empty in v1). An argument that points nowhere (unknown instance, missing path) exits 4 or 1 with its message on stderr and nothing on stdout.

`ds doctor --json` has `version`, `checkout`, `compose_file`, `ports` (`var`, `kind`, `default`, `source`, `file`, `service`, `target`), `findings` (`level`, `check`, `file`, `service`, `key`, `message`) and `summary` (`errors`, `warnings`).

## Tech stack

A single Rust binary named `ds` (crate `devslot`), edition 2024, clippy pedantic, no `unwrap` outside tests, unpublished.

| Need | Choice |
| --- | --- |
| CLI | `clap` (derive) |
| Reading the compose | `docker compose config --variables`, then `config --format json` with sentinel values, read with `serde_json`. No YAML parser. |
| `.env` | `dotenvy` for reading; home-made block writing between markers, through a temporary file and `rename` |
| Registry and config | `serde` + `toml_edit`, so hand-written comments survive rewrites |
| Vite detection, path globs | `ignore` and `globset` |
| Lock | `flock` on `registry.lock`, through the standard library |
| Processes and ports (Unix) | `rustix`: process scan, pidfd signals, port binding |
| Launching the app | A transient systemd user unit (`systemd-run --user`) that runs `ds internal launch-app`, which `exec`s `/bin/sh -c <run>`; `systemctl --user`, `journalctl --user` and the cgroup tree of the unit for the rest |
| Web interface | `httparse` (a parser only) with a bounded accept loop of its own: `tiny_http` has no bound on a header line, no read timeout and no connection cap; a thread per connection, every route a fixed `ds` subprocess. See [decisions](decisions.md) |
| Docker | Calls to the `docker compose` command, no SDK; `DEVSLOT_DOCKER` names another program |

Tests: unit tests next to the code, and integration tests in `tests/` with a fake `docker` (a script designated by `DEVSLOT_DOCKER`) so CI does not depend on a real daemon.
