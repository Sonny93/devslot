# Shortcuts for the commands of the README and CLAUDE.md. CI, the release and
# scripts/install.sh do not use this file.

cargo := "env -u RUSTUP_TOOLCHAIN cargo"

# Build the web interface, then ds in release mode.
build: interface
	{{cargo}} build --release --locked

# Everything CI checks.
check:
	{{cargo}} fmt --all --check
	{{cargo}} clippy --all-targets --locked -- -D warnings
	{{cargo}} test --locked
	cd src/ui_server/assets && node --test
	pnpm install --frozen-lockfile
	pnpm checks
	just visual

# Measure the interface in Chromium and save its screenshots in ui/visual/out/.
visual:
	pnpm install --frozen-lockfile
	pnpm exec playwright install chromium
	pnpm test:visual

# Install ds and the Claude Code plugin from this clone.
install:
	scripts/install.sh

# Front-end dev server, against the sandbox server of docs/commands.md.
dev:
	pnpm install --frozen-lockfile
	pnpm dev

[private]
interface:
	pnpm install --frozen-lockfile
	pnpm build
