# Make a project work with devslot

The only change devslot recommends, never requires: write the ports a compose file publishes as `${VAR:-default}`, so the default ports still work without devslot.

```yaml
services:
  postgres:
    ports:
      - '${DB_PORT:-5432}:5432'
```

`ds doctor` reports a literal port (`"5432:5432"`); ds does not remap it.

## Set up a project

A repository that has a compose file or a `dev` or `start` script and no `devslot.toml` is one to set up. `ds doctor` says so (`setup_missing`), with the names of those scripts and of the port variables of `.env.example`, never their values.

```sh
ds init --run 'pnpm install && pnpm dev' --web-port WEB_PORT
```

`--run` is the command that takes a fresh checkout to the ready app (see [What `run` must do](#what-run-must-do)). `--web-port` names the port variable of the web app: it is written in `[ports] extra` and `[web] port`. Neither is guessed. `ds init` creates `devslot.toml` and does nothing else: commit it yourself.

It refuses, writing nothing, when `devslot.toml` already exists (in a worktree, also when the main checkout has it), when `--run` is missing while there is a `dev` or `start` script or no compose file, and when the content would not be read back. It checks the syntax and the names, not that the app starts: create the file in a worktree to try it with `ds up` first.

With a compose file and no script, `ds init` alone writes a file that holds only a comment, and `ds up` then starts the services only. When the app lives in a subfolder, give its command with `--run`.

## What devslot changes

devslot never changes your project, apart from the `devslot.toml` that `ds init` creates on request. When the app hardcodes a port or a URL, or needs several processes, the project declares it in `devslot.toml` (`run`, `[ports] extra`, `[env]`, `[web] port`) and `ds doctor` says what to change. The sections below cover the usual cases.

## Vite

`VITE_HMR_PORT` is allocated whenever Vite is detected, because a custom server may read it outside `vite.config`. Vite itself uses the HMR port 24678 only in middleware mode (`server.middlewareMode`), when another server hosts it. A standalone dev server serves HMR on its own `server.port`, so it needs nothing for HMR: see the standalone section below.

In middleware mode, Vite has no environment variable for its HMR port. Add one line to `vite.config.ts`, which falls back to the default without devslot. From Vite 8, where `server.hmr.port` is deprecated:

```ts
server: { ws: { port: Number(process.env.VITE_HMR_PORT) || undefined } }
```

Before Vite 8, use `server: { hmr: { port: Number(process.env.VITE_HMR_PORT) || undefined } }`. AdonisJS projects on `@adonisjs/assembler` 8.6.1 or later need nothing: it reads `VITE_HMR_PORT` from the environment or the `.env` files, passes it to the dev server, and takes a free port when that one is busy. Earlier 8.x releases ignore the value (see [Known limitations](../README.md#known-limitations)). `ds doctor` does not warn about a project that depends on the assembler.

### Standalone Vite server

A Vite dev server that listens on its own port (a SPA with `server.port: 3333` that proxies to the API) hardcodes two ports: its own and the proxy target. Declare the front port in `[ports] extra` and in `.env.example`, then read both ports from the environment, with the old literals as fallback so the project still works without devslot:

```toml
[ports]
extra = ["WEB_PORT"]
```

```ts
import { defineConfig, loadEnv } from 'vite'

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, '../..', '')
  return {
    server: {
      port: Number(env.WEB_PORT) || 3333,
      strictPort: true,
      proxy: { '/api': `http://localhost:${env.PORT || 3334}` },
    },
  }
})
```

`strictPort` makes Vite fail instead of silently taking another port when the slot port is busy. Vite reads only the `.env` of its own folder: in a monorepo, where the block is in the root `.env`, load that file with `loadEnv` and the folder of the root, for the keys you need. Declare the keys in `.env.example` too, so `ds doctor` knows them.

**`env_file` rule.** The values in the block are host-side ports. A container that loads `.env` with `env_file` must pin its internal ports in `environment:`, which wins over `env_file`:

```yaml
  app:
    env_file:
      - .env
    environment:
      - DB_HOST=postgres
      - DB_PORT=5432
      - PORT=3333
```

**`[env]` builds values from the ports.** Use it for URLs that must follow the assigned ports, and to hand `DEVSLOT_INSTANCE` to a frontend or a mobile app, which only reads variables with its own prefix. Declare the key in `.env.example` too, empty:

```toml
[env]
DATABASE_URL = "postgres://localhost:${DB_PORT}/app"
EXPO_PUBLIC_DEVSLOT_INSTANCE = "${DEVSLOT_INSTANCE}"
```

```sh
# .env.example
EXPO_PUBLIC_DEVSLOT_INSTANCE=
```

The app can then show which instance it talks to. `DEVSLOT_INSTANCE` is also in the environment of everything `ds run` and `ds up` start.

## Per-instance host and cookies

Cookies ignore the port: two instances on `localhost` share their session, XSRF and OAuth state cookies and log each other out. Suffixing cookie names cannot reach `XSRF-TOKEN` or the state cookies of libraries. A host per instance isolates all of them, with no change in the app.

Name the web port in `devslot.toml` and build the URLs the app needs on the instance host:

```toml
[ports]
extra = ["WEB_PORT"]

[web]
port = "WEB_PORT"

[env]
APP_BASE_URL = "http://${DEVSLOT_HOST}:${WEB_PORT}"
```

`ds info --json` then gives `app_url` (`http://<DEVSLOT_HOST>:<port>`), the address to open in a browser. `DEVSLOT_HOST` is `<name>.localhost`: Chrome and Firefox resolve it to loopback and treat it as secure. Tools that are not browsers need `nss-myhostname` or `systemd-resolved`, and it does not work from a device without a tunnel; through an SSH tunnel on the same port, the browser of the other computer opens `app_url` as is. Details: [Configuration](configuration.md#per-instance-host-and-web-port).

## What `run` must do

`run` takes a fresh checkout to the ready app: it installs the dependencies, migrates, seeds or imports the data the app needs, then starts the server. A new worktree has no `node_modules` and an empty database, and `ds up` is the only thing to type there.

Chain the steps and `exec` the server last, so that it receives the stop signal in place of the shell:

```toml
run = "pnpm install && pnpm db:migrate && pnpm db:seed && exec pnpm dev"
```

A longer preparation fits in a script of the project, or in a recipe of its task runner (`just` is one example):

```toml
run = "./scripts/dev.sh"
```

```toml
run = "just dev"
```

`run` is replayed: by `ds restart`, by `ds reset` when the app was running, and by `ds up` after the app stopped. `ds up` leaves a running app as it is. So every step must be safe to run again on a database that already holds data: apply the pending migrations, and make the seed and the imports skip what is already there.

> **Warning:** a step that empties the database (`node ace migration:fresh`, `prisma migrate reset`, a `DROP`) deletes your data at every start of the app. To start over on purpose, use `ds reset`.

`ds up` waits 60 s for the web port. A first start can take longer (installing, importing): it then says `still starting`, exits 0, and `ds logs -f` follows it.

## Several processes

`run` is one command line, started in a systemd unit: every process it starts stays in the cgroup of the unit, a detached one (`setsid`, `nohup ... &`, the pm2 daemon) included, and `ds down` stops them all. When the app needs several processes (API, queue worker, front), make `run` a single command that keeps them as children and stops them together, for example `concurrently -k "node ace serve" "node ace queue:work"`, or a script that traps the signal and waits: devslot does not restart a process that dies. Besides the unit, `ds down` stops the instance's other processes (same user, working directory inside the checkout, not `ds` or its ancestors, a listener on a registered port or `DEVSLOT_RUN=<name>` in the environment, which only what `ds run` and `ds up` start carry); a process that only has `DEVSLOT_INSTANCE` (an editor started from a shell that ran `ds env`) is listed, never stopped. A worktree removal stops the same processes plus the ones with `DEVSLOT_INSTANCE=<name>`. Anything started under `ds run` inherits `DEVSLOT_RUN`, a shell (`ds run -- zsh`), a tmux server first started from it, an editor, or the children of `ds run -- claude` included, so `ds down` stops them: do not start a shell, tmux or an editor through `ds run`; use the `.env` block or `eval "$(ds env)"` for that. A process that a command of yours detaches outside the unit (a shell of yours, not the `run` key) escapes both.

## Fixed OAuth callbacks

An OAuth provider accepts only the callback URLs registered with it, so one URL cannot follow every instance, and the callback lands on that URL, not on the instance host. The state cookie was set on the instance host, so it is absent there. That holds for a separate callback variable and for forcing `PORT` in `devslot.local.toml` alike.

The flow that works:

1. Keep the callback variable on the registered URL (for example `OAUTH_CALLBACK_URL=http://localhost:3333/callback`). The code exchange keeps sending that registered `redirect_uri`.
2. Start the login from the instance's `app_url`. After the provider redirects to the registered URL, replace the origin in the address bar with the origin of `app_url`, keeping the path and the query. The state cookie is then present and the exchange succeeds.

This needs the request on the registered URL to keep its URL. When another instance (often the main checkout) listens there and redirects on a state mismatch, the code is lost. So in development only, when its state cookie is absent, the app should show the callback URL instead of redirecting, so it can be reopened on the instance host.

The files `devslot.toml` and `devslot.local.toml` are described in [Configuration](configuration.md).

## Work through pull requests or a protected branch

With several remotes and none chosen, `ds worktree land` pushes nothing: `ds doctor` warns (`push_remote_ambiguous`) and `git config remote.pushDefault <name>` chooses one.

`ds worktree land` pushes the base branch after the fast-forward. When the project does not push to its base directly (pull requests, a protected `main`), set `push = false` once:

```toml
[land]
push = false
```

`ds worktree land` then only fast-forwards the local base and pushes nothing, the branch included (exit 0, `base=disabled`). The agent pushes the work branch itself and says that a pull request is to open. Put the key in `devslot.local.toml` instead to apply it on one machine only. See [Worktrees](worktrees.md#push-and-remote-branch).
