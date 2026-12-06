---
name: devslot
description: Use in a repository that has a compose file, a devslot block in .env or a devslot.toml, and whenever you need this checkout's own ports, URLs, database or services (start the stack, find the database port or the app URL, reset the data, run a command with the instance environment). Several checkouts and agents share this machine; devslot gives each one its own ports and compose project.
---

# devslot

devslot gives each checkout or worktree of a project its own slot of ports and its own compose project, and writes them in a block at the end of `.env`. Other agents work on the same machine at the same time, so everything you start or delete must stay inside this checkout's instance.

## Rules

- Start the services with `ds up --no-run`. Plain `ds up` then runs the `run` key of `devslot.toml` in the foreground and does not return: use it only as a background command, when you also want the app. To run a command with the instance environment, use `ds run -- <command>`.
- Stop the app and the services with `ds down`: it also stops the processes this instance started earlier, even in another turn, and keeps the data.
- Read ports and URLs with `ds info --json`. Never guess or hardcode them: 3333, 5432 and 24678 are the defaults of other instances.
- Reset the data with `ds reset` (everything) or `ds reset <service>` (one service). It deletes the data and starts the services again.
- Never run `ds rm`, `ds prune`, `ds worktree rm`, `docker compose down -v`, `docker volume rm` or remove containers by hand: that can delete another agent's data. Ask the user when something has to be removed.
- The guard refuses any command whose text contains `ds rm`, `ds prune`, `ds worktree rm` or `ds hook`, even inside a quoted string. To search for one of them in files, use a pattern such as `ds.rm` instead of `ds rm`.
- When the devslot worktree guard is on (the session start says so), the main checkout is for reading and searching only: before editing files or running `ds up`, `ds run` or `ds reset`, enter a worktree with the EnterWorktree tool, with a short name taken from the task, and never work around a refusal through Bash. Run `ds worktree land` only after the user's explicit go-ahead on the committed work (the "ok, livre" of the delivery, or `/devslot:finish`): it fast-forwards the base, then pushes it (never forced, and you never push the base yourself), and deletes the branch of the worktree on the remote when that is safe. It is fast-forward only, so when the base moved, run `git rebase <base>` in the worktree, resolve the conflicts, commit, and run `ds worktree land` again.
- When the user asks to remove this session's worktree, leave it with the ExitWorktree tool, action `remove` and `discard_changes: true` (Claude Code cannot check a worktree devslot created; devslot's own hook keeps a worktree that holds unsaved work or that another session uses). Never leave with `keep` and then hand the user a removal command. When ExitWorktree says the worktree was kept, run `ds ls`, which says why, and tell the user.
- Once the user gave that go-ahead, close the task without asking anything about the worktree or the conversation: run `ds worktree land` with an explicit Bash timeout of 180000 ms, then read the line that starts with `land: ` and the exit code (no line, or an unreadable one: keep the worktree). Only when the exit code is 0 and the line says `base=pushed` or `base=no-remote`, leave with ExitWorktree, action `remove` and `discard_changes: true` (removing it also stops the app and deletes the instance's containers and volumes, so no `ds down` first). `base=disabled` (`[land] push = false`): keep the worktree, push the branch (`git push origin <branch>`, never the base) and report "branch pushed, pull request to open". Exit 3: keep the worktree and report the reason in the line (for `ambiguous-remote`, give `git config remote.pushDefault <name>`); never force. End with a report readable alone: what moved on the base, how many commits of the base outside the branch were pushed too when the land output says so, then either "worktree and branches deleted, you can close the conversation" or what remains and why. The user can also type `/devslot:finish`, which is the go-ahead.
- devslot never changes the project: when the app hardcodes a port or a URL or needs several processes, the project declares it in `devslot.toml` (`run`, `[ports] extra`, `[env]`, `[web] port`); `ds doctor` says what to change, see [Make a project work with devslot](https://github.com/Sonny93/devslot/blob/main/docs/project-setup.md). Never work around it by running on the default ports.
- If `ds info` says the checkout is opted out, do not run `ds up` without asking the user first: `ds rm` opted it out on purpose.
- `DEVSLOT_INSTANCE` names this instance. Show it in logs or on a health endpoint when that helps tell instances apart.
- When the checkout cannot be isolated (a compose file with `container_name`, a literal port), `ds doctor` explains why and what to change.

## Good to know

- `ds info --json` gives the `url` of each web port: use it instead of building `http://localhost:<port>` yourself. When it has `app_url`, open that one: it uses the instance's own host, so the cookies of other instances do not mix with yours. When you give the user a URL of this instance, also give the `tunneler` command and link that `ds info --json` gives, when it has them: they open the instance from the user's computer.
- A service's own CLI (psql, redis-cli) runs with `ds run -- docker compose -f <dev compose> exec <service> <cli>`: `ds run` pins the instance's Compose project.
- The block at the end of `.env` already gives the instance's ports to commands that read `.env` (the app, its tests, Compose), so plain commands work without `ds run`. Never edit the block by hand: ds rewrites it.
