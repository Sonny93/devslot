/**
 * The sentences of the removal window about what blocks a removal, what
 * devslot kept and what to run in a terminal.
 */

import { type MessageDescriptor, i18n } from '@lingui/core';
import { msg, plural, t } from '@lingui/core/macro';

import { unknownText } from '#format.ts';

const SAFE_SHELL_WORD = /^[A-Za-z0-9_./:@%+=,-]+$/;

export type Blocker = {
	code?: unknown;
	count?: number;
	id?: string | null;
	title?: string | null;
	pid?: number;
	comm?: string;
	/** For a leftover: the entry that stands in the way. */
	path?: string;
	/** For a leftover: an instance registered below it. */
	name?: string;
};

export type ReportedProcess = { pid?: number; comm?: string };

export type Kept = { code?: string; date?: string };

export function processText({ pid, comm }: Readonly<ReportedProcess>): string {
	return `${comm ?? unknownText()} (pid ${pid ?? unknownText()})`;
}

function lostCommits({ count = 0 }: Readonly<Blocker>): string {
	return plural(count, {
		one: '# commit found nowhere else: it would be lost.',
		other: '# commits found nowhere else: they would be lost.',
	});
}

const BLOCKER_TEXTS: Record<string, (blocker: Blocker) => string> = {
	unexamined: () =>
		t`devslot could not check everything: nothing proves that this worktree holds no work to lose.`,
	uncommitted_changes: ({ count = 0 }) =>
		plural(count, {
			one: '# uncommitted change.',
			other: '# uncommitted changes.',
		}),
	unreachable_commits: lostCommits,
	session: ({ title, id }) => {
		const session = title ?? id ?? unknownText();
		return t`A Claude Code session uses it: ${session}.`;
	},
	process: (blocker) => {
		const running = processText(blocker);
		return t`A process runs in it: ${running}.`;
	},
	locked: () =>
		t`The worktree is locked: git worktree unlock first, in a terminal.`,
	main_checkout: () => t`This is the main checkout: it cannot be removed.`,
	changed: () => t`The worktree changed since the preview.`,
	busy: () => t`Another creation or removal of this worktree is running.`,
	git_failed: () => t`git could not examine the worktree.`,
	app_not_stopped: () => t`The app of the instance could not be stopped.`,
	holds_files: ({ count = 0 }) =>
		plural(count, {
			one: 'It holds # file git cannot check.',
			other: 'It holds # files git cannot check.',
		}),
	nested_repository: ({ path = unknownText() }) =>
		t`A git repository is inside: ${path}.`,
	mount_point: ({ path = unknownText() }) =>
		t`Something is mounted on ${path}.`,
	foreign_owner: ({ path = unknownText() }) =>
		t`${path} belongs to another user: devslot cannot delete it.`,
	holds_instance: ({ name = unknownText() }) =>
		t`The instance ${name} is registered inside it.`,
};

const KEPT_TEXTS: Record<string, MessageDescriptor> = {
	unsaved_work: msg`it held unsaved work`,
	uncommitted_changes: msg`it had uncommitted changes`,
	unreachable_commits: msg`it had commits found nowhere else`,
	session: msg`a session was using it`,
	process: msg`a process was running in it`,
	locked: msg`it was locked`,
	main_checkout: msg`it is the main checkout`,
	unexamined: msg`devslot had not been able to check everything`,
	changed: msg`it had changed during the removal`,
	busy: msg`another removal was running`,
	git_failed: msg`git had not been able to examine it`,
	app_not_stopped: msg`its app had not stopped`,
};

/** One sentence for a blocker; a code this page does not know is named. */
export function blockerSentence(blocker: Readonly<Blocker>): string {
	const code = typeof blocker.code === 'string' ? blocker.code : unknownText();
	return Object.hasOwn(BLOCKER_TEXTS, code)
		? BLOCKER_TEXTS[code](blocker)
		: t`other reason (${code}).`;
}

export function keptSentence(kept: Readonly<Kept>): string {
	const code = kept.code ?? unknownText();
	const reason = Object.hasOwn(KEPT_TEXTS, code)
		? i18n._(KEPT_TEXTS[code])
		: t`other reason (${code})`;
	const date = kept.date ?? unknownText();
	return t`Kept by devslot on ${date}: ${reason}.`;
}

/** The path as a shell word, so the terminal command shown can be pasted. */
export function shellWord(text: string): string {
	return SAFE_SHELL_WORD.test(text)
		? text
		: `'${text.replaceAll("'", "'\\''")}'`;
}

/** The same preview in a terminal, never the forcing option. */
export function terminalCommandOf(path: string): string {
	return `ds worktree rm ${shellWord(path)}`;
}

/** The preview of a folder asked by its identifier, which deletes nothing. */
export function previewCommandOf(id: string): string {
	return `ds worktree rm --id ${shellWord(id)} --dry-run`;
}

/**
 * For a leftover with files only: the terminal lists them and asks before it
 * deletes them.
 */
export function forcedRemovalCommandOf(id: string): string {
	return `ds worktree rm --id ${shellWord(id)} --force`;
}

/** Gives a folder a container wrote as root back to the user. */
export function takeBackCommandOf(path: string): string {
	return `sudo chown -R "$USER" ${shellWord(path)}`;
}
