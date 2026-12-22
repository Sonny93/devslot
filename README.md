# devslot

Run several instances of the same dev stack on one machine: each checkout or worktree gets its own block of ports and its own compose project. `ds` is the command line; a Claude Code plugin gives each agent session its own worktree, registers it and keeps agents away from other instances' data.

## Status

0.1 is the first public version and it is not stable yet: commands, `devslot.toml` and the rules the plugin gives agents may change between 0.x versions. See the [changelog](CHANGELOG.md).

## Why

**Purpose.** Every checkout of a project publishes the same ports (Adonis 3333, Postgres 5432, Vite HMR 24678) and shares the same compose project name. Two worktrees, or two coding agents working in parallel, then share containers and volumes: a `migration:fresh` in one wipes the other's database. devslot gives each checkout a stable slot of ports and a compose project named after its path, writes the values where Compose and the app already read them, and keeps a machine-wide registry so two projects never collide.

**Users.** A developer running several checkouts of Docker Compose based projects on one Linux machine, and the coding agents (Claude Code and others) working in those checkouts at the same time. The app itself runs outside Docker.

**Stakes.**
- Data isolation: a mistake lets one instance wipe or read another instance's database.
- Secrets: devslot reads `.env` files that hold credentials, and its output is read by agents and can end up in transcripts or logs. No `.env` value is ever printed.
- Untrusted checkouts: `ds doctor` and the automatic registration hook run on repos the user may not have reviewed (fresh clones, agent sessions). Reading a repo must never run code from it.
- Other work on the machine: devslot never stops or removes containers, volumes or compose projects it did not create for the current checkout; a shared server is removed only when no instance uses it and it holds no database it did not create. The app it starts runs in one systemd user unit per instance, `devslot-app-<instance>.service`, and only `devslot-app-*` units are ever stopped. Removing a worktree (`ds worktree rm`, the `WorktreeRemove` hook) acts on that worktree's instance, stops only its app and processes, and refuses while another session or program uses the worktree, or when a closing session would delete uncommitted changes or commits found nowhere else. A removal refused for a passing reason is tried again with the same checks, never forced, and the app and containers of an instance whose worktree is gone are stopped without deleting anything (see [Automatic cleanup](docs/rules.md#automatic-cleanup)). A folder of the worktrees root that git does not know is removed only on request, and only there: without any file, by `rmdir`; its files go only when a person confirms them in a terminal. `ds worktree land` deletes a remote branch only when it is the branch of its own worktree and every condition of the [Worktrees](docs/worktrees.md#land-the-work-on-its-base) section holds: the remote branch of another worktree, or one pushed from elsewhere, is never deleted.
- The local web interface: `ds ui start` leaves a server without authentication running on `127.0.0.1`, and any page open in the browser of the user, or any program of the same user, can send it requests; a request can start, stop or remove an instance, or remove a folder of a project that has none. The server only runs a fixed set of `ds` commands, never puts anything a request carries on a command line except a validated instance name or folder identifier and a digest, and refuses a request that a web page could not have been trusted to send.

**Non-goals.**
- Production or remote deployment: devslot is a dev tool.
- Sharing anything but a Postgres server between instances (see [Shared services](docs/rules.md#shared-services)). devslot starts the app in a systemd user unit and stops it, but it supervises nothing itself: restarting a crashed app is up to the project. The only part of devslot that stays running is the optional web interface, started with `ds ui start` and stopped with `ds ui stop`. A host per instance (`<name>.localhost`) exists, opt-in through `[web] port`; named URLs through a proxy do not.
- Remapping ports written as literals in a compose file: they are reported, not managed.
- Windows and macOS: the code stays portable, nothing is tested there.

**Hard constraints.**
- A repo works the same with or without devslot: after a clone or a `ds rm`, the default ports work.
- The only writes in a project are a delimited block at the end of `.env` and, for a project with a test database on a shared Postgres server, of `.env.test` (plus creating those files when they are missing), and a new `devslot.toml` that `ds init` creates on request, each announced with the file path. devslot never writes into a file that git does not ignore. The worktree hooks, `ds worktree add` and `ds worktree rm` also create git worktrees (in the worktrees folder) and remove linked worktrees and their branches; a branch is deleted only when it is named like the worktree folder and merged into the branch of the main checkout or into its recorded base.
- `ds worktree land` is the one command that moves an existing branch, and only by a fast-forward. When the branch is checked out (in the main checkout or in another worktree) it runs `git merge --ff-only` there, so it updates those files and runs the repository's `post-merge` hook (the repository's own code, run by git); a branch that no checkout has is advanced with `git fetch .`. Another worktree with uncommitted changes to tracked files is refused. It never forces, stashes or resets. After the fast-forward it pushes the base (never forced; it runs the repository's `pre-push` hook, git's own code), unless `[land] push = false` (read in the main checkout, and in the base itself when the main checkout is not on it) or there is no remote, and it deletes the worktree's branch on the remote only when the base was pushed, that remote branch holds work of the branch and is merged into it, it is named like the worktree folder and no other local branch uses it. It refuses when the branch adds a path that already exists untracked or ignored where it lands, so it overwrites no file git does not track there.
- The app of an instance belongs to the instance, not to the session that started it: it survives the session and stops with `ds down`, `ds rm`, `ds prune` or the removal of its worktree. It gets the tool versions of the project's `mise.toml` through the mise shims, whoever launched it, and a memory ceiling that a committed `devslot.toml` can never set.
- The web interface listens on `127.0.0.1` only, never starts by itself (no start at boot, nothing in the hooks), and an action it runs outlives it: stopping or crashing the server never interrupts one. Agents never use it: the `PreToolUse` hook refuses `ds ui start` and `ds ui stop` and any command that names its address.
- Two changes to a project are recommended, never required: writing published ports as `${VAR:-default}`, and adding a `scale` line to a Postgres or mailpit service (`scale: ${POSTGRES_SCALE:-1}`, `scale: ${MAILPIT_SCALE:-1}`) so that its instances can share one server.
- Integrations (Tunneler, proxies, process managers) are optional.


## Install

Requires Linux x86_64, Docker with the Compose plugin, git and a systemd user manager (`systemctl --user`) to run the app; `ds up --no-run` needs none. Download the package for your distribution from the [releases page](https://github.com/Sonny93/devslot/releases) (`<v>` is the version):

```sh
sudo apt install ./devslot_<v>_amd64.deb                  # Debian, Ubuntu
sudo pacman -U devslot-<v>-1-x86_64.pkg.tar.zst           # Arch Linux, CachyOS
```

Both install `ds` in `/usr/bin`. Then add the Claude Code plugin: `setup-plugin.sh` points it at the release of the installed `ds`, so the two match exactly.

```sh
/usr/share/devslot/setup-plugin.sh
```

On another distribution, unpack `devslot-<v>-x86_64-linux.tar.gz` and run `./install.sh`: it copies `ds` to `~/.local/bin` (or `$DEVSLOT_BIN_DIR`; the directory must be on your `PATH` because the plugin hooks call `ds` by name) and runs `setup-plugin.sh`. To verify a download, put it next to `SHA256SUMS` and run:

```sh
sha256sum -c SHA256SUMS --ignore-missing
```

After an upgrade, run `setup-plugin.sh` again and restart your Claude Code sessions: the session start tells the agent when `ds` and the plugin come from different releases.

### From source

Requires rustup too (the toolchain is pinned in `rust-toolchain.toml`), and, to build the web interface embedded in `ds`, Node (the version in `.node-version`) and pnpm. From a clone of this repository, on `main`:

```sh
scripts/install.sh
```

Run it again after every pull. It builds the web interface, then builds and installs `ds` (the hooks run the installed `ds`, and it must be on your `PATH` because the plugin hooks call it by name), then adds the plugin on the first run or updates it on the next ones. Claude Code keeps its own copy of the plugin, named after the commit of the clone, and refreshes it only on request: that is the update step. Restart your Claude Code sessions afterwards. The script warns when the plugin comes from another clone than the one you ran it in, or when you run it from a worktree or a branch other than `main`.

By hand, the same steps are:

```sh
cargo install --path . --locked
claude plugin marketplace add <path to the clone, or Sonny93/devslot>   # first install
claude plugin install devslot@devslot                                   # first install
claude plugin marketplace update devslot                                # after a pull
claude plugin update devslot@devslot                                    # after a pull
```

The plugin adds a `devslot` skill, a `/devslot:finish` command that closes a worktree task in one step (lands the work on the base branch, removes the worktree and so stops its environment), and four hooks (`WorktreeCreate`, `WorktreeRemove`, `PreToolUse` on `Bash` and on the file-writing tools, `SessionStart`). The `WorktreeCreate` hook replaces Claude Code's own worktree creation, and sessions started with `claude --worktree` need extra setup: see [Worktrees](docs/worktrees.md).

## Quick start

In a project that has a compose file for development, or a `devslot.toml` that declares an app or ports (`run`, `[ports] extra`, `[web] port`):

```sh
ds doctor    # review the project: what ds manages, what would break isolation
ds up        # register this checkout, write the .env block, start the services, then the run key (--no-run: services only)
ds info      # name, slot, host, ports and URLs of this instance (--json for scripts)
ds rm        # delete the instance's data, remove the block, opt the checkout out
```

## How it works

**Slots.** The machine has a range of ports (20000 to 29999 by default) cut into slots of 50. A checkout that is registered owns one slot: each port variable ds manages (`PORT` when `.env` or `.env.example` defines it, the ports the compose file publishes, `VITE_HMR_PORT` when Vite is detected, and the variables of `[ports] extra`) gets a port inside it. The registry in `~/.local/state/devslot/registry.toml` keeps every instance of the machine, so two projects never collide.

**The `.env` block.** ds copies the values of the instance into a delimited block at the end of `.env`, so Compose, your app and your tests all read them, with or without `ds`:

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

`COMPOSE_PROJECT_NAME` gives the instance its own containers, volumes and networks. ds only writes in a `.env` that git ignores, and creates it from the main checkout's `.env` (or `.env.example`) when a new worktree has none. `[write] enabled = false` turns off every write to `.env` and `.env.test`.

**Set up a project.** When a repository has a compose file or a `dev` or `start` script and no `devslot.toml`, the session start tells the agent to run `ds doctor` when it needs the app, to propose the file it shows, and to run `ds init` after your agreement: see [Make a project work with devslot](docs/project-setup.md#set-up-a-project).

**Worktrees.** With the plugin, each Claude Code session gets its own worktree and instance, and the hooks register, protect and remove them; `ds worktree add <name> --from <branch>` creates one that starts from a chosen branch: see [Worktrees](docs/worktrees.md).

**Worktree guard.** Off until `[worktrees] require` in the global config lists the checkouts it covers. In a covered main checkout the agent reads and searches; the `PreToolUse` hook refuses its file writes (`Edit`, `Write`, `MultiEdit`, `NotebookEdit`) and `ds up`, `ds run` and `ds reset`, and tells it to enter a worktree with the `EnterWorktree` tool. It writes there, in a linked worktree. After the user approves the committed work, the agent runs `ds worktree land`, which fast-forwards the base onto the worktree's branch and then pushes it (see [Worktrees](docs/worktrees.md#land-the-work-on-its-base)). A main checkout covered by the guard is not registered by the hooks. See [Worktrees](docs/worktrees.md#worktree-guard) and [Configuration](docs/configuration.md).

**Web interface.** `ds ui start` starts a small server on `http://localhost:19999` (`[ui] port` in the global config) in its own systemd user unit; `ds ui stop` stops it. It answers a small API that runs the same `ds` commands (the state of the machine, start, restart, stop and remove of an instance, logs, removal of a worktree or an empty folder that has no instance) and serves a page that shows the projects of the machine, their worktrees and the state of their apps. It is for you, not for agents: see [Commands](docs/commands.md#the-web-interface).

**Opt-out.** `ds rm` records the checkout as opted out: the hooks leave it alone until an explicit `ds up` or `ds run` registers it again.

To configure a project, see [Configuration](docs/configuration.md) and [Make a project work with devslot](docs/project-setup.md). The commands are listed in [Commands](docs/commands.md). Exit codes: 0 success, 1 a refusal or an error in the project, 2 the tool itself failed or invalid usage; `ds run`, and `ds up` with a `run` key, exit with the code of the command they run.

## Rules for agents

The plugin's skill gives Claude Code these rules. For other agents (Codex, Cursor and others), paste this block into an `AGENTS.md`:

```markdown
## devslot

This repository runs several instances of its dev stack on one machine, one per checkout, through devslot (`ds`). Other agents work on the same machine.

- `ds up` starts the services, then the app (the `run` key) in the background as a systemd unit, and returns: it waits for the web port to answer, up to 60 s, so give Bash an explicit timeout of 240000 ms; it exits 6 with the last log lines when the app fails to start. Start the services only with `ds up --no-run`. Read the app's output with `ds logs` (`-f` follows, `-n <lines>`), and apply a change of `devslot.toml`, `.env` or `[env]` with `ds restart`. When you hand the work back for review, leave the environment running. Run a command with the instance environment with `ds run -- <command>`.
- `run` takes a fresh checkout to the ready app: it installs the dependencies, migrates, seeds, then starts the app, and it can be replayed without losing data. So start with `ds up`, not with these steps by hand. `ds up` leaves a running app as it is; `ds restart` replays `run` from the start. "still starting" (exit 0) is not a failure: a first start can take longer than 60 s, read `ds logs`. When the app fails because a step is missing from `run`, propose to add it to `devslot.toml` rather than doing it by hand each time.
- Stop the app and the services with `ds down`: it stops the app's unit and every other process this instance started earlier, even in another turn, and keeps the data.
- Read ports and URLs with `ds info --json`. Never guess or hardcode them: 3333, 5432 and 24678 are the defaults of other instances. When it has `app_url`, open that one (the instance's own host keeps cookies apart). When you give the user a URL of this instance, also give the `tunneler` command and link that `ds info --json` gives, when it has them (they open the instance from the user's computer). A service's own CLI runs with `ds run -- docker compose -f <dev compose> exec <service> <cli>`.
- devslot never changes the project, with one exception: after the user's agreement, `ds init` creates a new `devslot.toml`. Otherwise, when the app hardcodes a port or a URL or needs several processes, the project declares it in `devslot.toml` (`run`, `[ports] extra`, `[env]`, `[web] port`); `ds doctor` says what to change (see [Make a project work with devslot](https://github.com/Sonny93/devslot/blob/main/docs/project-setup.md)). Never work around it by running on the default ports.
- Reset the data with `ds reset` (everything) or `ds reset <service>` (one service). `ds reset` deletes the data, starts the services again, and starts the app again when it was running (give Bash the same 240000 ms timeout as `ds up`); `ds reset <service>` leaves the app running: `ds restart` replays its preparation.
- Note what the worktree is for with `ds describe "<one line, 200 characters at most>"`, and add `--ticket <https link of the ticket>` when the work has one (`--clear-ticket` removes it): `ds ui` shows both. Run it when you start the work and again when its subject changes; a `Stop` hook asks once per session when no description was written. The registry is never edited by hand for it.
- Never pass `--instance` to `ds`: it targets another instance by name, for the user and remote clients, and an agent only acts on its own instance.
- Never use `ds ui` or its address, and never open it in a browser: it is the user's interface.
- Never run `ds rm`, `ds prune`, `ds worktree rm`, `ds shared`, `docker compose down -v`, `docker volume rm` or remove containers by hand: it can delete another agent's data. Ask the user.
- When `ds info --json` gives a port with a `shared` key, that service of this instance lives on a shared server of the machine (one per image), not in a container of the project: the port is already in the environment and the `.env` block. A Postgres has one database and one role per instance, whose credentials are there too, and `ds psql` opens `psql` on it; a mailpit is one inbox where you also see the mails of other instances. Never stop, remove or empty a shared server: it holds the databases or the mails of other instances.
- When the devslot worktree guard is on (the session start says so), the main checkout is for reading and searching only: before editing files or running `ds up`, `ds run` or `ds reset`, enter a worktree with the EnterWorktree tool, with a short name taken from the task, and never work around a refusal through Bash. Run `ds worktree land` only after the user's explicit go-ahead on the committed work (the "ok, livre" of the delivery, or `/devslot:finish`): it fast-forwards the base, then pushes it (never forced, and you never push the base yourself), and deletes the branch of the worktree on the remote when that is safe. It is fast-forward only, so when the base moved, run `git rebase <base>` in the worktree, resolve the conflicts, commit, and run `ds worktree land` again. The base does not have to be checked out in the main checkout: checked out in another worktree, it moves there with its files, and is refused while that worktree has changes. One landing at a time per base: when another one is in progress, run `ds worktree land` again.
- `ds worktree add <name> [--from <branch>] [--base <branch>]` creates a worktree on a branch `<name>` started from a local or already fetched branch, and prints its path (give Bash an explicit timeout of 180000 ms). Use it when the work must start from another branch than the main checkout's: then enter it with EnterWorktree and the same name, or start the other session with `claude --worktree <name>`. The base `ds worktree land` advances is `--base`, else the local branch of `--from`, else the branch of the main checkout.
- To remove this session's worktree when the user asks, leave it with the ExitWorktree tool, action `remove` and `discard_changes: true` (devslot's hook keeps a worktree that holds unsaved work or that another session uses); never leave with `keep` and then hand the user a removal command. When ExitWorktree says it was kept, run `ds ls`, which says why, and tell the user.
- Once the user gave that go-ahead, close the task without asking anything about the worktree or the conversation: run `ds worktree land` with an explicit Bash timeout of 180000 ms, then read the line that starts with `land: ` and the exit code (no line, or an unreadable one: keep the worktree). Only when the exit code is 0 and the line says `base=pushed` or `base=no-remote`, leave with ExitWorktree, action `remove` and `discard_changes: true` (removing it also stops the app and deletes the instance's containers and volumes, so no `ds down` first). `base=disabled` (`[land] push = false`): keep the worktree, push the branch (`git push origin <branch>`, never the base) and report "branch pushed, pull request to open". Exit 3: keep the worktree and report the reason in the line (for `ambiguous-remote`, give `git config remote.pushDefault <name>`); never force. End with a report readable alone: what moved on the base, how many commits of the base outside the branch were pushed too when the land output says so, then either "worktree and branches deleted, you can close the conversation" or what remains and why. The user can also type `/devslot:finish`, which is the go-ahead.
- A new `devslot.toml` sets the project up only once it is on the base: report it when it does not get there by itself (the work that holds it is abandoned or never delivered, so the project stays to set up; `[land] push = false`, so it arrives by the pull request of the branch).
- When `ds doctor` says a service could run on a shared server, propose it once in the session, with the `scale` line it gives and what it changes: an empty database on the common server, the old volume kept until `ds reset` or a removal, one mailpit inbox for all instances. When the user refuses for good, propose `[shared] enabled = false`, only if no service of the project is already shared (the key turns off all sharing).
- If `ds info` says this checkout is opted out, do not run `ds up` without asking the user.
- `DEVSLOT_INSTANCE` names this instance; show it in logs or on a health endpoint when useful.
- `ds doctor` explains why a checkout cannot be isolated.
```

## Known limitations

- **AdonisJS apps use their HMR slot port only from `@adonisjs/assembler` 8.6.1.** Earlier 8.x releases ignore `VITE_HMR_PORT` and pick the port themselves (24678 when free, else a random free port), so two servers started in the same second can both take 24678. Upgrade the assembler, or start the servers a few seconds apart.
- **Filters a repository configures for itself are not run.** devslot empties them before it counts uncommitted files, so that looking at a repository never runs its code: with `git-crypt` or `git lfs install --local`, a file git has not refreshed can count as changed, and the removal then asks for `--force`.
- **A file git is told not to look at counts as uncommitted.** git never says whether a file marked `--assume-unchanged` or `--skip-worktree` was edited, so while it is on disk the removal of its worktree asks for `--force`.
- **A refused worktree removal is silent in Claude Code.** When the `WorktreeRemove` hook refuses (another session uses the worktree, it holds uncommitted changes or commits found nowhere else, or another creation or removal of it is running), Claude Code does not show the hook's message (agent view shows a shortened one): `ExitWorktree` only reports that the worktree was kept, and the worktree stays. `ds ls` gives the reason and lists these worktrees. devslot tries a removal again once a passing cause is gone (see [Automatic cleanup](docs/rules.md#automatic-cleanup)); else remove them with `ds worktree rm <name>` from a terminal (it shows the work, and needs `--force` to delete it).
- **Deleting a session from agent view keeps its worktree** unless you declare the `WorktreeRemove` hook in your settings. See [Sessions deleted from agent view](docs/worktrees.md#sessions-deleted-from-agent-view).
- **Sessions started with `claude -p` keep their worktree.** Claude Code never fires `WorktreeRemove` for them, so the worktree, its instance and its data stay until you run `ds worktree rm <name>`.
- **Sessions started with `--tmux` skip the plugin's `WorktreeCreate` hook.** See [Worktrees](docs/worktrees.md#sessions-started-with-claude---worktree-name---tmux) for the hooks to declare yourself.
- **A server started without `ds run` may survive a worktree removal.** Its process listening on an instance port is stopped, but a parent that respawns it (for example `node ace serve` run by hand) is only listed. Servers started through `ds run` or `ds up` are stopped entirely.
- **Cookies are not isolated by port.** Two instances opened on `localhost` with the same session cookie name log each other out. Set `[web] port` so the app is opened on the instance's own host (`<name>.localhost`), which keeps cookies apart: see [Make a project work with devslot](docs/project-setup.md#per-instance-host-and-cookies).
- **Dev and local prod share the compose project** of a registered checkout, so `just prod` runs on the dev database volume. Workaround: `-p <name>` in the prod recipe (see the [spec](docs/spec.md)).
- **A session that only `cd`'d into a worktree is seen once it ran `ds up`, `ds run` or `ds reset` there.** Containers started by hand (`docker compose up`) and agents other than Claude Code stay invisible: another session's removal can delete their data. The lease lasts as long as the session's `claude` process (`/clear` and subagents included), so `ds worktree rm` from a terminal needs `--force` while it runs. See [Worktrees in use](docs/worktrees.md#worktrees-in-use-linux-only).
- **Processes are stopped on Linux only.** Elsewhere, a worktree removal stops nothing and lists nothing, and it cannot tell that another session uses the worktree.

## Develop

The checks CI runs (see [`.github/workflows/ci.yml`](.github/workflows/ci.yml)):

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
pnpm install --frozen-lockfile
pnpm checks
pnpm exec playwright install chromium && pnpm test:visual
```

The web interface of `ds ui` is in `ui/` (React and TypeScript). `cargo` embeds the bundle built in `ui/dist` and never runs Node: build it with `pnpm build` before `cargo build`. `pnpm test:visual` measures the interface in Chromium against the mockup (layout, colours, sizes, accessibility) and saves its screenshots in `ui/visual/out/`. Without a bundle, a debug build serves a page that says so and a release build fails. `pnpm dev` serves the interface with reload against the sandbox server of [Commands](docs/commands.md).

With [just](https://github.com/casey/just) installed, `just check`, `just build`, `just install`, `just dev` and `just visual` run these commands.

## Documentation

- [Commands](docs/commands.md): reference of every `ds` command
- [Configuration](docs/configuration.md): `devslot.toml`, `devslot.local.toml` and the global config
- [Make a project work with devslot](docs/project-setup.md): compose rules, `env_file`, Vite, `DEVSLOT_INSTANCE`
- [Worktrees](docs/worktrees.md): creation, lifecycle, worktrees in use, stopped processes
- [Specification](docs/spec.md)
- [Decisions](docs/decisions.md)
- [Releasing](docs/releasing.md): how a maintainer cuts a release
- [Changelog](CHANGELOG.md)

## License

MIT, see [LICENSE](LICENSE).
