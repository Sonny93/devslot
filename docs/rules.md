# Business rules

## Devslot projects

- A checkout is a devslot project when it has a dev compose file, or a devslot configuration that declares an app or ports (`run`, `[ports] extra`, `[web] port`). A `[compose] file` that names a missing file is an error, not a project without compose.
- A project is registered on its own (hooks) when it is in `[auto]`, the user did not remove its instance, and it is not a main checkout covered by the worktree guard. Without compose there is no compose project and no service: `ds up` only starts the app.
- When the compose file of a registered checkout goes away (a branch switch) while its entry lists services or a shared database, the hooks leave the entry as it is. Only `ds up` updates it.
- With no `.env` and neither the main checkout's `.env` nor a `.env.example`, devslot creates a `.env` (mode 0600) that holds its block only, and only if git ignores it: otherwise it refuses and says what to add to `.gitignore`. A source that exists but cannot be used (a linked `.env.example`, a file over 1 MiB) is still a refusal.

## Setting up a project

- `ds init` is the only command that creates in a project a file meant for git: a new `devslot.toml`, on an explicit request, never from a hook. It changes no existing file, writes nothing in git, calls no Docker and runs no code of the repository. It never guesses the command that starts the app or the web port.
- `ds doctor` proposes and changes nothing.
- A checkout is to set up when it has no `devslot.toml` but a compose file devslot would use, or a `dev` or `start` script in its root `package.json`. It is ready when it has a `devslot.toml` and something to launch (`run`, a declared port or a compose file). Otherwise it has no state. Telling this reads files only. An opt-out is read from the registry and is not a third state.
- The session start proposes the setup in the main checkout and in its worktrees, registered or not. It says nothing when the main checkout has a `devslot.toml` or is opted out, or when `[auto] exclude` covers the checkout or its main checkout (`[auto] include` does not count).
- The agent proposes the setup once per session, when it has to start the app or give its address, and runs `ds init` only after the user's agreement. It commits `devslot.toml` alone. It never gives the user an SSH tunnel to run by hand.
- A `devslot.toml` created in a worktree reaches the base with the work, by `ds worktree land`. The agent reports it when it does not get there by itself: the work is abandoned or never delivered, or `[land] push = false`. One committed in the main checkout stays a local commit: the agent never pushes the base, and the next `ds worktree land` does.

## Worktrees

- `ds worktree add <name>` creates the worktree where the hook would, on a branch of the same name. Its recorded base is `--base`, else the local branch of `--from`, else the branch of the main checkout. It never fetches.
- `ds worktree land` only fast-forwards the base, checked out or not. A base checked out in another worktree advances there with its files, and is refused while that worktree has uncommitted changes to tracked files. A base checked out nowhere advances without any file moving.
- One landing at a time per base.
- Uncommitted files are counted whatever git is configured to hide (untracked files, submodule changes), and a file marked `--assume-unchanged` or `--skip-worktree` counts while it is on disk. Counting never runs code of the repository or of its submodules: the filters they configure for themselves are emptied (the ones the user configured stay) and no git that only looks at a repository lets a partial clone fetch. When that cannot be guaranteed (a filter name that is not UTF-8, a submodule whose files are elsewhere), or when an object is missing, the worktree counts as not examined and is kept.
- A removed worktree loses its local branch when it is named like the worktree folder and merged into the branch of the main checkout or into its recorded base.
- The remote branch of another worktree is never deleted, and ds never forces the push of a base.
- A landing is remembered until the remote branch of the worktree is settled, so that running it again after a failure can still delete that branch.

## Tunneler link

- With `[tunneler] host` set, `ds info` (text and `--json`) and the SessionStart context give a command and a link; `tunneler.command` always carries the full instance name.
- The short link `tunneler://ds/<host>/<hash>` is emitted only when the hash is the last segment of the instance name (after the last `-`), holds 4 to 16 lowercase hexadecimal digits, and no other instance of the registry has a name ending with the same segment.
- Otherwise the link is the long form `tunneler://devslot/<host>/<instance>`. There is no setting to choose the form.
- `ds ls --json` carries the same `tunneler` object for each instance, omitted without a valid `[tunneler] host`.

## The listing

- `capabilities` announces `"instance"` when `--instance` is accepted.
- `--instance <name>` of `ds up`, `ds down`, `ds restart` and `ds logs` is for people and remote clients: a session only acts on its own instance, and the `PreToolUse` hook refuses any `ds` command with `--instance` from an agent.
- `ds ls --json` stays version 1 and only grows: a client ignores the keys and the `capabilities` it does not know.
- `app` is omitted when the checkout has no `run` key, `null` when systemd could not answer, and `stopped` with `since: null` when systemd does not hold the unit (after a reboot).
- `starting` means the unit is active and nothing of it listens on the configured web port yet.
- `sessions` never proves a worktree is free: a session started without the hook or the plugin is seen only through its process, or not at all. The title is the one at the start of the session.
- `ds ls` runs no `git` and no `claude`, and one `docker ps`: the branch is read from `HEAD`, regular files only, 1 KiB at most (the `origin` of a repository from at most 64 KiB of its `.git/config`). Only for an instance whose folder is gone and that shows no data yet does it also run one `docker volume ls`, and each of these Docker calls is bounded to 5 s.
- A folder is gone only when the system says it does not exist. A folder that cannot be read stays present: nothing is erased or forgotten.
- `ds ls` forgets, without asking, a gone instance whose parent folder exists and that leaves nothing (no container, even stopped, no volume, no shared database, no loaded app unit, no running process that devslot launched for it), and says so on stderr. It forgets nothing when Docker or systemd does not answer, or while a removal or a creation of that worktree is in progress.
- `capabilities` announces `"services"`, `"kept"` and `"activity"` for the `services`, `kept_worktrees` and `last_activity` keys.
- `services` lists all the compose services of an instance, published or not, and `image` is always present (`null` when unknown). A service with `build:` alone has no image; `services` is absent for an entry not yet refreshed by `ds ensure`.
- A service port gets a `url` only when its image is of a known family and its `target` serves a web page (`mailpit` 8025); its `kind` stays `service`.
- `last_activity` is the most recent date among the git index, `logs/HEAD` and the session leases of the worktree, read with `stat` on regular files only. It does not see an edit with no git or `ds` command, and an editor that refreshes the index advances it.
- A kept worktree has a `code` of the closed list (`main_checkout`, `locked`, `process`, `session`, `uncommitted_changes`, `unreachable_commits`, `unsaved_work`, `unexamined`, `changed`, `busy`, `git_failed`, `app_not_stopped`, `other`); a client reads an unknown code as `other`.

## Projects in the listing

- `ds ls` and the web interface list the projects of the machine with their worktrees (registered or not), clones, leftovers and broken links, read again at each listing. `git worktree add` is not blocked and no git hook is installed.
- Devslot looks in the parent folder of the worktrees root, three levels down and without entering a repository, in the worktrees root itself, and in the repositories the registry or a worktree names. It reads folders and small files: it runs neither `git` nor any code of a repository, follows no symbolic link and stays on its disk. The walk around the worktrees root reads 20,000 entries at most, and the reading of the worktrees root and of the worktree records as many of its own, so that a large folder cannot hide worktrees; beyond that the list says it is partial, and a folder left unread is never called a leftover.
- A worktree is recognized only when its `.git` file and the repository's record of it name each other and the repository keeps that record, whether the repository is bare or not. In doubt the folder is a broken link, never a leftover: a broken link may hold work, and only `git worktree repair` is proposed for it, unless its record, or a record of the same name, belongs to a live worktree (the repair could take that registration) or its `.git` file does not name a record in one plain line.
- A leftover is a folder of the worktrees root that has no `.git`, or whose repository can be read and no longer knows it. A folder that only groups worktrees is not one.
- A clone is a full repository whose `origin` is that of another one higher in the tree; repositories at the same level are separate projects. Clones are only listed. The address of an `origin` is never shown: it can hold a token.
- The projects shown are those ready, and those with a worktree, a clone, a leftover or a broken link. A project to configure without any such folder or instance is set apart: folded in the column of `ds ui`, counted in `ds ls`. One that has a folder stays listed, marked to configure. The other repositories are counted. `ds ls --all` names every project, `ds ls --json` always gives them all. Two projects of the same name are marked.
- The last landing is one per project, kept in the state folder of devslot: `ds worktree land` still succeeds when it cannot write it.
- `ds ls --json` announces `"projects"` for the `projects` and `projects_partial` keys.

## The description of a worktree

- The description and the ticket link belong to the instance: removing the instance or its worktree deletes them with it, and a new registration of the same checkout keeps them.
- A ticket link is `https://` with a domain host, no credentials, no backslash and no hidden character, and what is stored is what a WHATWG parser gives back. The domain shown next to a link comes from that same parse (punycode for a Unicode name), so the text a person reads is the host a click goes to.
- devslot never opens or fetches the link. A registry edited by hand with a value that breaks these rules reads as absent.
- The `Stop` hook blocks at most once per session, never outside a registered checkout, and never fails the stop: an error lets the session end.

## The app

- `run` takes a fresh checkout to the ready app: dependencies, migrations, starting data, then the start. It can be replayed without losing data.
- `ds up` does not start a running app again; `ds restart` replays the whole of `run`.
- The app belongs to the instance, not to the session that started it: it survives the session, and `ds up` from another session finds it running.
- Once `ds up` returned, nothing of devslot stays running but the optional web interface server (see below): the app runs in its own systemd user unit.
- The tool versions of the app are those of the project's `mise.toml`, through the mise shims, whoever launched it: the `PATH` of the caller never reaches the app.
- The memory ceiling of an app comes from the global config or `devslot.local.toml`, never from `devslot.toml`.
- A removal refused because the worktree is in use never stops the app.
- No app outlives its registry entry: `ds rm`, `ds prune` and a worktree removal stop the unit before they forget the instance, and keep the entry when they cannot.
- A repo works the same with or without devslot: the `run` key is a plain shell command that runs by hand too.
- `ds reset` stops the running app, resets the data, starts the services again, then starts the app again. An app that was not running is not started.
- `ds reset <service>` does not touch the app.
- No data is deleted before the app is stopped, when devslot can know it (the one exception: systemd cannot be reached, and `ds reset` then warns that the app was neither checked nor started again).
- An app that runs while the `run` key is gone is stopped and not started again (exit 6). When the deletion or the services fail, the app stays stopped (exit 1). When only the start of the app fails, the data is reset (exit 6).

## Removing a worktree by instance name

- A removal asked by instance name or with `--json` is never forced: any blocker refuses it, checked again after the processes are stopped. `--force` stays with a person in a terminal.
- The preview lists everything the removal would lose; a count git could not make is the blocker `unexamined`, never zero, and a worktree with a blocker is not removable.
- A removal that gets a digest with `--expect` refuses (`changed`) when the folder was replaced or the removal would do something else than the preview said.
- Removing an instance leaves its neighbours alone: another instance of the same project keeps its worktree, its data and its registry entry.
- The hook still refuses `ds worktree rm` (with or without `--instance`) to agents.
- The removal of an instance whose folder is gone lists what remains (containers, volumes, shared databases, app, running processes) and asks to confirm when anything remains. A live session blocks it without `--force`. It touches neither git nor the branch.
- Forgetting and removing a gone instance touch only the registry entry, the data and the processes of the instance named.
- The removal and `ds prune` stop what devslot launched for a gone instance (`DEVSLOT_RUN` names it) before deleting anything, and keep the instance when a process survives: left running, it would reach the database of the next instance given the same ports. A shell or an editor that only carries `DEVSLOT_INSTANCE` is never stopped.
- Any other process still in the deleted folder blocks the removal without `--force`, keeps the instance in `ds prune` and in `ds ls`, and is never signalled.

## Removing a folder of the inventory

- A folder of the inventory is removed by its identifier (`ds worktree rm --id`, `projects[].checkouts[].id` of `ds ls --json`), looked up again just before acting. An unknown identifier, an instance name included, removes nothing. A clone and a broken link are never removed.
- A worktree, registered or not, is removed as by its path.
- A leftover (a folder of the worktrees root that git does not know) is removed only when it is a real folder strictly inside that root.
- A leftover without any file loses its folders by `rmdir` only: a file that appears meanwhile stays, and the removal fails.
- A leftover with files is deleted only by a person in a terminal, with `--force`: the preview gives their number, size and first names and says that git cannot check them, a confirmation is asked (`--yes` skips it), and a content that changed since the preview is refused. `--json`, and so the web interface, never deletes a leftover that holds a file.
- `--force` never passes: a program or a session in the leftover, a git repository below it, anything mounted in it, an entry of another user (the refusal gives the `sudo chown` command to run first) or an instance registered below it.
- The app and the containers of the instance of a leftover stop first, then the folder goes, then its data (volumes, database, registry entry). A folder that stays keeps the data.
- `ds ls --json` gives `is_empty` for a leftover: it lies in the worktrees root and holds folders only.

## Automatic cleanup

`ds ls`, and so an open page of the web interface, launches it when something is due, as its own systemd user service: one at a time, one attempt a minute per worktree, logged in the journal. Without systemd there is none. `ds ls` itself runs no git.

- A removal Claude Code asked for and that was refused is tried again once what refused it is gone: a program or a session in the worktree, a lock, unsaved work. Other refusals (git error, app that does not stop, and refusals noted by an earlier version) are not.
- A retry runs every check of the first time and never forces. It refuses when there is uncommitted work, or a commit no branch carries. It keeps a branch that is not merged.
- A retry is taken back by a session started, resumed or entered in the worktree, by a start or a reset of its instance, by `ds run` in it, and by a commit, even the one that saves the work the removal was refused for, including while the retry runs. Only a new request removes the worktree after that.
- The app and the containers of an instance whose worktree is gone are stopped: a registered linked worktree whose folder, or the `.git` of whose folder, is gone while the parent folder exists, with no program of somebody else in it. No data is deleted: volumes, database and registry entry stay. A main checkout is never concerned.

## The web interface

- A starting, stopping or pending state shows the turning indicator of the UI library next to its words; it is decorative, the words say the state.
- The server starts only with `ds ui start` (never at boot, never from a hook) and stops with `ds ui stop`, which exits 0 when nothing runs. It runs in the user unit `devslot-ui.service` (`devslot-ui-<8 hex digits of the state folder hash>.service` when the state folder is not the default one), outside `devslot.slice`.
- The binary embeds only the interface built from the sources and lockfile of its commit: no generated file is tracked by git, cargo never runs Node, and a release build fails without the built bundle. A debug build without it serves a page saying how to build it.
- It listens on `127.0.0.1` only, on `[ui] port` (19999 by default). A port used by another program exits 5 and starts nothing. `ds doctor` reports a `[ui] port` that is invalid or inside the slot range.
- Every route runs one fixed `ds` command. Only an instance name (`[a-z0-9][a-z0-9_-]{0,254}`) or the identifier of a folder of the inventory (16 lowercase hexadecimal digits), checked on the raw path, and a digest reach a command line, the name or the identifier as one element; the working folder is `/` and standard input `/dev/null`. A folder without instance is addressed under `/api/checkouts/{id}`, which offers its removal preview and its removal only: an identifier is never read as an instance name, and the page never sends a path.
- Every `/api/*` request must carry a local `Host`, the header `X-Devslot-UI: 1`, the same `Origin` as the `Host` on a POST, no `Sec-Fetch-Site` other than `same-origin` or `none`, and come from a connection of the same user. There is no CORS, cookie, token or query string.
- One action at a time per instance or folder (409 `instance_busy`), at most 4 commands at once and 16 connections (429 `busy`), a request of 8 KiB at most without a body, read within 10 s.
- An action runs in its own transient scope `devslot-ui-action-<instance>` (`devslot-ui-action-checkout.<identifier>` for a folder without instance), not in the unit of the server: `ds ui stop` or a crash of the server never interrupts it, and its result stays in `ui/actions/` of the state folder for the next `ds ui start` or `ds ui status`.
- A server whose binary was replaced on disk refuses actions with 503 `outdated` until `ds ui stop && ds ui start`; `ds ui start` on a server started by another build or with other folders says so and restarts nothing.
- Agents never use `ds ui` or its address: the `PreToolUse` hook refuses `ds ui start` and `ds ui stop` (except with both `XDG_STATE_HOME` and `XDG_CONFIG_HOME` set to other absolute folders, the sandbox of the commands page) and any tool input that names a loopback host with the real port.
- The page is in French or English. By default it follows the languages of the browser: the first of `navigator.languages` that is French or English, English when none is. A selector offers « follow the browser », Français and English; the choice is kept in the local storage of the browser and never sent to the server. Texts that come from `ds` are shown as they are, in either language.
- The page shows the state of `ds ls --json`, read again periodically: every 5 s while the page has focus, every 30 s while it is visible without focus, never while the tab is hidden, at once when it becomes visible again. While a displayed instance is starting or stopping, or an action of the page is running, it is read every second, focused or not (still never while hidden); the interval counts from the end of the previous read. An action of the page starts from a gesture; only the reading of the state is periodic, and that read may finish an earlier request (see [Automatic cleanup](#automatic-cleanup)). One read at a time, 10 s at most, and the answer of a read that started before an action or before it ended is ignored.
- A worktree is inactive when it is linked (not the main checkout, `worktree` is `true`), has no session, has no app running and no program outside devslot on its web port, and its `last_activity` is 7 days old or more. An unknown `last_activity` is never inactive. This is only a hint: the removal preview stays the guard.
- When the interface does not answer (network error, timeout, unreadable answer, `listing_failed`, `outdated`, a newer `ui_version`), the page keeps the last state it read, shows a banner with the time of that read and disables every action; the reads go on and the banner goes away at the first success.
- Every text that comes from `ds` is rendered as text, never as markup, inside a translated sentence too. A link is rendered only when it passes a filter parsed by `new URL()`: `https:` for a ticket, `http:` on `localhost` or `<label>.localhost` with a numeric port for an address of an instance, `tunneler:` for Tunneler; otherwise the text stays plain. Durations are computed against `read_at` of the server, never the clock of the browser. A value the page does not know is shown as unknown (« inconnu »).
- Buttons of an instance, each run by one click on the page: Start (Démarrer) is `ds up`, Restart (Redémarrer) `ds restart`, Stop the app (Arrêter l'app) `ds down --app-only` (the app alone, its services keep running), Stop all (Tout arrêter) `ds down` (the app, then the processes of the user in the worktree that hold a registered port, were started by `ds run` or `ds up`, or run in the app's cgroup, then the services of the instance), all with the instance name. Stop all exists only for an instance with services of its own, never stops a shared service, names the `other_listeners` it can stop and says that open sessions are not stopped. There is no confirmation dialog: the services keep their data. An instance without app (no `run` key) has one main button, Start the services (Démarrer les services, `ds up`), only when it has services of its own and `services_running` is not `true` (stopped or unknown): once they run it has none, and Stop all stays in its menu. Its results speak of its services, never of an instance or an app that runs, and it never counts as a running app.
- Open (Ouvrir) is decided by the configuration: an instance with a `tunneler` url opens it (`tunneler://`, same tab), otherwise the app address opens in a new tab; Direct address (Adresse directe) is always offered in the panel. An app running outside devslot only offers Open: ds neither starts nor stops it.
- The menu of a row also opens with a right click on the row (the browser's own menu stays on links), Shift+F10 or the Menu key; it holds the same entries as its ⋯ button.
- The list filters worktrees by activity (all, running, inactive) and, separately, by session (all, with, without): a worktree has a session when `sessions` lists one, which like inactivity is only a hint. An inactive worktree has no session, so the two choices that contradict each other are disabled.
- While an action runs (pending on the page or listed in `actions` by the server) every action button of that instance is `aria-disabled` (the menu entries are disabled), the row and the panel are `aria-busy`, and a second click launches nothing.
- Every result of an action is a toast, one per instance or folder: a new result replaces the previous one. A success closes on its own; a failure and an unknown result (« résultat inconnu ») stay until closed. An answer lost during an action is an unknown result, never a failure, and the state is read again. The toast of a failure shows the last line of the output; for an instance it leads to its panel, where Last action (Dernière action) keeps the whole output, which can be copied, until the page is reloaded.
- Once an action ended, the server forgets the `ds ls` it was running, so the read that follows an action never joins a listing that started before it.
- The page shows the last 200 lines of the journal of an app, read when the panel opens and on Read again (Relire), never by the periodic read: it does not follow the journal. Each line has its terminal escape sequences removed and its other control and bidirectional characters shown as escapes, at most 2000 characters; the whole is 256 KiB at most.
- The page removes a worktree or a leftover only after an unblocked preview, with the digest of that preview, and never forces: Remove the worktree… (Supprimer le worktree…, in the menu of the row and as the button at the bottom of the panel, never for the main checkout while its folder exists, off while an action runs on the instance or the interface does not answer) opens a modal window that reads `GET /api/instances/{name}/removal` each time it opens, never a kept preview. A preview with a blocker (including `unexamined`: devslot could not check everything) has no Remove (Supprimer) button and points to the same preview in a terminal (`ds worktree rm <path>`), never to the forcing option; the window says what is stopped and deleted (branch, shared databases, ignored files) just above the button. The request carries the digest of the preview shown (`POST /api/instances/{name}/remove/{digest}`), a worktree that changed since is refused (`changed`) and shown again as a new preview, and a lost answer is never read as a failure. Closing the window stops nothing: the end of the removal arrives as a result, like the one of any action. The server waits up to 100 s for a preview (git may take about 80 s when it hangs) and 10 min for a removal.
- An instance whose folder is gone shows « Folder not found » (« Dossier introuvable »), is never inactive, and offers only its removal (no Open, Start, Restart, Stop or journal), main checkout included.
- Instances are grouped by repository, as the projects of the listing (see [Projects in the listing](#projects-in-the-listing)): two repositories with the same name stay apart and are told apart by their parent folder. When the listing gives no project, they are grouped by their `project` name.
- The removal window of a folder without instance works as the one of an instance (`GET /api/checkouts/{id}/removal`, `POST /api/checkouts/{id}/remove/{digest}`). For a leftover it lists what was checked, the number of empty folders that go and the data of its instance when it has one; blocked by an entry of another user, it gives the `sudo chown -R "$USER" <folder>` command to copy.
- A folder without an instance has a row that opens no panel. An unregistered worktree offers to copy its path and Remove the worktree… (Supprimer le worktree…), in its menu. A leftover that holds folders only (`is_empty`) has Remove… (Supprimer…); one that holds files shows the command `ds worktree rm --id <identifier> --force` to copy and has no button; one whose content devslot did not read, and a clone, offer nothing. A broken link offers the `git worktree repair` command to copy, unless its path holds a character that would hide or reorder what is pasted, or the repair could harm another worktree. A copied path is quoted as a shell word, and one with such a character is not copied. The page of all projects counts these folders in one line per project. They have no app and no session, so both filters hide them unless set to « all », except on the page of a project without instance, which has no filters.
- An instance behind a broken link keeps its row and its app actions, but the page offers no removal of it: the folder may hold work git cannot check.
- The Services page (`#services`) is read-only: it offers no action on a server or a service, only the links to open a web interface (`url` of a port, `localhost` only) and to the panel of an instance. It shows the shared servers of `shared` joined to the instances by `shared[].name` = `ports[].shared.server` (the `name` is never split) and the own `services` of each instance (a service a shared server replaced is not one of them); the instances whose services are not read yet are named as such. A family or a state it does not know reads as unknown (« inconnu »).

## Shared services

- A compose service of the Postgres family can run on one server shared by every instance of the machine, with one database and one role per instance. It qualifies only with an exact image tag, no `build`, no `command` or `entrypoint`, no bind mount of repository files (init scripts that only create the test database apart, see below), nothing depending on it, a published port that is a managed variable, and `POSTGRES_USER`, `POSTGRES_PASSWORD` and `POSTGRES_DB` each a whole `${NAME}` or `${NAME:-default}` with no other `POSTGRES_*` variable. It opts in with `scale: ${POSTGRES_SCALE:-1}`; without that line `ds doctor` reports it as a candidate and nothing changes. `ds doctor` also warns (`shared_port_published`) when another compose file publishes the port variable of a shared service, which would take the port of the shared server. `[shared] enabled = false` in `devslot.toml` turns sharing off for the project.
- One server per exact image (`devslot-postgres-<tag>`, never `latest`), published on `127.0.0.1` in slot 0 of the port range, which no instance ever gets.
- `ds up` and `ds run` create the server and the database; `ds ensure` and the hooks make no Docker call. The port, the scale (`0`) and the credentials reach the `.env` block and the environment only once the registry records the database as created.
- `ds info` and `ds ls` print the server port and the database names, and `ds env` the server port, never the role, the password or the superuser.
- `ds reset` and `ds reset <service>` recreate the empty database. The removal of an instance (and `ds prune`, and the removal of its worktree) drops its database and its role only, then the server when no instance uses it and it holds no database besides `postgres`.
- devslot refuses to change a container, volume, role or database that does not carry its mark (label `devslot.shared`, role comment `devslot:<identity>`).
- A new image tag means another server and a new, empty database. The old database stays until the instance is removed, and comes back if the tag does.
- An instance role never gets a way to the superuser: before any role exists, `CONNECT` on `postgres` and `template1` and `CREATE` on their `public` schema are revoked from `PUBLIC`, and superuser scripts search `pg_catalog` only.
- A compose file that names a variable devslot reserves (`GIT_*`, `COMPOSE_*`, `BASH_ENV`, ...) for the scale, user, password or database is not shared.
- Each instance that shares a Postgres with a test database has its own test database (`<database>_test`), never a common one.
- The only writes of devslot in a project are its blocks in `.env` and `.env.test` (and the creation of those files), only in files git ignores, and `ds rm` removes them; and the new `devslot.toml` of `ds init` (see [Setting up a project](#setting-up-a-project)).
- The name of the database on a shared server reaches the project through those blocks only, never through the environment of a command. Without writing (`[write] enabled = false`), nothing is shared.
- devslot never runs a script of the repository: an init script is only read, and the service is shared only when it does nothing but create the test database.
- A mailpit service can run on one server shared by every instance of the machine: one inbox per exact image, where each instance sees the mails of all the others. It qualifies with an exact image tag of v1.15.1 or later (older images cannot say they are ready), no `build`, no `command` or `entrypoint`, no bind mount of repository files, nothing depending on it, its SMTP port (1025) and its web port (8025) both published through managed variables and no other published port, no `MP_*` variable besides `MP_SMTP_AUTH_ACCEPT_ANY` and `MP_SMTP_AUTH_ALLOW_INSECURE`, and the `scale: ${NAME:-1}` line. It has no database, role or password.
- A shared mailpit takes two ports of slot 0 and keeps its mails in its own volume, so they survive a restart. It accepts any SMTP login, so that a project that sends one still works.
- `ds reset` of an instance never empties the common inbox; `ds shared reset <server>` does. The server and its volume are removed when its last instance leaves.
- `ds psql [service]` opens `psql` on the database of the instance, outside the server container. `ds shared restart <server>` and `ds shared reset <server>` are for the user: the hook refuses `ds shared` to agents.
