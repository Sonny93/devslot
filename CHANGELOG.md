# Changelog

All notable changes to devslot are written here for the people who use it. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/) (0.x: a minor version may break compatibility).

## [Unreleased]

### Added

- The project column of `ds ui` folds the projects to configure that have no folder under « # projects to configure », and `ds ls` counts them in its last line instead of naming them (`ds ls --all` still does). A button beside « Projects » explains the three groups of the column.

- A worktree removal that was refused for a program, a session, a lock or unsaved work is tried again once the cause is gone, with the same checks and never forced. A session in the worktree, a start or a reset of its instance, `ds run` in it or a commit takes the retry back. The app and the containers of an instance whose worktree no longer exists are stopped; volumes, database and registry entry stay. It needs systemd, and runs after a `ds ls` or while the web interface is open.

- `ds worktree rm --id <identifier>` removes a folder of the projects listing: a worktree, registered or not, or a leftover of the worktrees root (with its files only from a terminal with `--force`). `ds ls --json` gives `is_empty` for a leftover.

- The web interface removes an unregistered worktree and a leftover that holds no file, after a preview, and gives the command to copy for a leftover with files.

- `ds ls` and the web interface list the projects of the machine with their worktrees (registered or not), clones, leftovers and broken links, and the result of the last `ds worktree land` of each project. `ds ls --all` also names the repositories that have nothing to show. `ds ls --json` gains `projects` and `projects_partial` (`capabilities`: `projects`); existing keys are unchanged.

- `ds worktree add <name> [--from <branch>] [--base <branch>]` creates a worktree that starts from a chosen branch, local or already fetched, and records the base `ds worktree land` advances. `claude --worktree <name>` or `EnterWorktree` then reopens it.

- `ds worktree land` lands onto a branch that the main checkout does not have: checked out nowhere, or in another worktree that has no uncommitted change. One landing at a time per target branch.

- `ds init [--run '<command>'] [--web-port <VARIABLE>]` creates the `devslot.toml` of a repository that has none. The session start proposes it when a repository has a compose file or a `dev` or `start` script and no `devslot.toml` (stop it with `ds rm` in the main checkout or `[auto] exclude`), and `ds doctor` shows how (`setup_missing`). `ds doctor` also warns when several remotes are configured and none is chosen (`push_remote_ambiguous`), and the agent rules propose a shared server when `ds doctor` reports a candidate.

- A compose file is no longer needed: a `devslot.toml` that declares `run`, `[ports] extra` or `[web] port` is enough for the hooks to register a checkout and its worktrees, and `ds up` then only starts the app, after checking its ports (exit 5). With no `.env` nor anything to create it from, `ds` creates one that holds its block only.

- `ds ls --json` and `ds info --json` give, per port, `default`: the port the variable takes when the app runs without devslot (for example 3333 for the web port). The key is omitted when unknown, and entries registered before it gain it at their next registration.

- The web interface removes a worktree without forcing: « Supprimer le worktree… », in the menu of a row and at the bottom of the panel, opens a window that shows what would be lost, offers Supprimer only when devslot would accept the removal, and sends the digest of that preview.

- `ds down --app-only` stops the app unit alone and leaves the processes and services of the instance running. The page of the web interface gets its action buttons: Démarrer, Redémarrer, Arrêter, Tout arrêter and Ouvrir, with a menu in the panel.

- `ds restart` and `ds logs [-f] [-n <lines>]`, and the exit codes 6 (the app failed to start) and 7 (no systemd user manager) of `ds up`. `[app] memory_max`, `memory_max_total` and `path` in the global config, and `[app] memory_max` in `devslot.local.toml`.

- `ds ls --json` gains a `capabilities` list and, per instance, `branch`, `app` (state, since, memory, failure), `sessions` (live Claude Code sessions with their id and title) and `other_listeners`; `ds ls` prints an `APP` column. The `SessionStart` hook records each session for it.

- `ds ls --json` gains, per instance, `services` (name, image, build, running), `last_activity` and `tunneler`, and at the root `kept_worktrees` with a `code` for each (`capabilities`: `services`, `kept`, `activity`). A service port of a known web image (mailpit 8025) gets a `url`. `ds ensure` refreshes older registry entries once to store the images.

- `--instance <name>` on `ds up`, `ds down`, `ds restart` and `ds logs`: act on a registered instance from any folder, for remote clients. Exit 4 for an unknown name, 5 for a port used by another program. The hook refuses `--instance` from agents; `ds ls --json` lists `"instance"` in `capabilities`.

- `ds worktree rm --instance <name>` removes the worktree of a registered instance from any folder, never forced. `--dry-run` shows what would be lost, and `--json` (with `--dry-run` or `--yes`) writes the preview or the outcome as one JSON object, with the blockers named by the same codes as `ds ls --json`. `--expect <digest>` refuses when the worktree is not the one that was previewed. Exit 4 for an unknown instance.

- `ds ui start`, `ds ui stop` and `ds ui status`: a local web interface server, started on demand in its own systemd user unit and listening on `127.0.0.1` only (port 19999, `[ui] port` in the global config). It runs a fixed set of `ds` commands through a small API and serves a page shell. `ds ls --json` gains a `ui` key and the `"ui"` capability; `ds doctor` checks `[ui] port`. The hook keeps agents away from it.

### Changed

- Removing a worktree also deletes its branch when it is merged into its recorded base, not only into the branch of the main checkout.

- The docs, the help of `ds up` and `ds restart` and the agent rules now say that the `run` key takes a fresh checkout to the ready app (install, migrate, seed, then start), so it has to be safe to replay.
- `ds reset` now stops a running app before deleting the data and starts it again once the services are back, so its `run` key replays its preparation (exit 6 when the app cannot be started again). An app that was not running is not started, and `ds reset <service>` leaves the app running.

- The web interface has the look of its new mockup: light or dark after the system setting, a sidebar of projects with their running apps (a drawer on a phone), a summary of the machine, one list per project, a panel per instance and a Services page of the shared servers and of the services each instance runs for itself. The result of an action is a notification that stays on a failure and leads to the whole output in the panel, and the page follows a start or a stop every second. The header and the sidebar stay on screen: only the page under them scrolls. A right click on a row opens its menu. The list filters by activity and, separately, by live session.

- Installing from a clone needs Node (the version in `.node-version`) and pnpm: `scripts/install.sh` builds the web interface of `ds ui`, now written with React, and embeds it in `ds`. The release packages carry the license notices of what it bundles.

- **Breaking:** `ds up` and `ds restart` exit 5 instead of 1 when a port of the instance is used by another program.

- **Breaking:** `ds up` starts the `run` key in the background, in a systemd user unit, and returns, instead of running it in the foreground. The app survives the session, uses the tool versions of the project's `mise.toml`, and is stopped by `ds down`, `ds rm`, `ds prune` and the removal of its worktree. `ds up` no longer exits with the code of the app (126 and 127 are gone); without a systemd user manager it exits 7: use `ds up --no-run`. The environment of the caller no longer reaches the app: put its variables in `.env` or `[env]`.

- With a `[tunneler] host`, the link of `ds info` (`tunneler.url` in `--json`, text, session start) is now the short form `tunneler://ds/<host>/<hash>` when the hash at the end of the instance name is unique on the machine, and still the long `tunneler://devslot/<host>/<instance>` otherwise. It needs Tunneler 0.8.0 or later, which accepts `tunneler://ds/` links: update Tunneler first, older versions refuse the short link. The `tunneler.command` is unchanged.

### Fixed

- Counting the uncommitted files of a worktree no longer follows `status.showUntrackedFiles` or an ignored submodule setting, which could hide work from a removal.

- Counting those files no longer runs the clean filters a repository configures for itself. With `git-crypt` or `git lfs install --local`, a file git has not refreshed can count as changed.

- A file marked `--assume-unchanged` or `--skip-worktree` counts as uncommitted while it is on disk, so that a removal no longer deletes its local edit without `--force`.

- Looking at a repository no longer makes a partial clone fetch what it lacks, which ran the commands its configuration names.

- A leftover holding a bare repository is kept, like one holding a clone.

- The commands `ds` shows with a path are quoted for the shell, so that a path with a space or an apostrophe can be pasted as it is. The refusal of a locked worktree says to unlock it first and ends with the whole command.

- `ds worktree land` run again after a push that failed (exit 3) deletes the branch of the worktree on the remote instead of keeping it as not merged.

- The `WorktreeRemove` hook no longer refuses a removal because the session being deleted is still exiting: it waits up to 10 seconds for it. Deleting sessions from agent view also needs the hook in your settings, see [Sessions deleted from agent view](docs/worktrees.md#sessions-deleted-from-agent-view).

## [0.1.0] - 2026-11-22

### Added

- Port slots and a compose project per checkout: each checkout or worktree of a project gets its own block of ports and its own compose project, so two instances never share containers, volumes or ports. A machine-wide registry keeps every instance apart.
- A delimited block at the end of the project's `.env` carries the instance's ports, `COMPOSE_PROJECT_NAME` and `DEVSLOT_*` values, so Compose, the app and the tests read them with or without `ds`. devslot only writes in a `.env` that git ignores.
- `ds up`, `ds down`, `ds run`, `ds env`, `ds ensure` and `ds reset` start, stop and reset the instance and run commands with its environment.
- `ds info`, `ds ls` and `ds doctor` show the instance (ports, URLs, services), list every instance of the machine, and review a project without starting or writing anything. `ds rm` and `ds prune` delete the data of an instance and opt a checkout out.
- `devslot.toml` and `devslot.local.toml` declare what a project needs: the command to run, extra ports, environment variables and a per-instance host (`<name>.localhost`) that keeps cookies apart.
- Worktrees: `ds worktree land` fast-forwards the main checkout's branch onto the worktree's branch, `ds worktree rm` removes a worktree and its instance, and an optional worktree guard keeps agents from editing the main checkout.
- A Claude Code plugin gives each session its own worktree and instance through hooks, brings a `devslot` skill with the rules for agents, and adds the `/devslot:finish` command that lands the work and removes the worktree.
- `ds ls --json` and `ds info --json` give scripts and other tools a stable, versioned description of the instances.
- Tunneler integration: with a `[tunneler] host` in the global config, `ds info` and the session start give the command and the link that open the instance from your computer.
- Packages for Debian and Ubuntu (`.deb`), Arch Linux (`.pkg.tar.zst`) and other Linux x86_64 distributions (archive with an install script), with checksums.

[Unreleased]: https://github.com/Sonny93/devslot/compare/v0.1.0...main
[0.1.0]: https://github.com/Sonny93/devslot/releases/tag/v0.1.0
