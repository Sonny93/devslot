/**
 * The sentences of the removal window about what blocks a removal, what
 * devslot kept and what to run in a terminal.
 */

import { UNKNOWN_TEXT, pluralize } from '#format.ts';

const SAFE_SHELL_WORD = /^[A-Za-z0-9_./:@%+=,-]+$/;
const UNKNOWN_CODE_PREFIX = 'autre raison';

export type Blocker = {
	code?: unknown;
	count?: number;
	id?: string | null;
	title?: string | null;
	pid?: number;
	comm?: string;
};

export type ReportedProcess = { pid?: number; comm?: string };

export type Kept = { code?: string; date?: string };

export function processText({ pid, comm }: Readonly<ReportedProcess>): string {
	return `${comm ?? UNKNOWN_TEXT} (pid ${pid ?? UNKNOWN_TEXT})`;
}

function lostCommits({ count = 0 }: Readonly<Blocker>): string {
	const found = pluralize(
		count,
		'commit introuvable ailleurs',
		'commits introuvables ailleurs'
	);
	return `${found} : ${count > 1 ? 'ils seraient perdus' : 'il serait perdu'}.`;
}

const BLOCKER_TEXTS: Record<string, (blocker: Blocker) => string> = {
	unexamined: () =>
		"devslot n'a pas pu tout vérifier : rien ne prouve que ce worktree ne contient pas de travail à perdre.",
	uncommitted_changes: ({ count = 0 }) =>
		`${pluralize(count, 'modification non commitée', 'modifications non commitées')}.`,
	unreachable_commits: lostCommits,
	session: ({ title, id }) =>
		`Une session Claude Code l'utilise : ${title ?? id ?? UNKNOWN_TEXT}.`,
	process: (blocker) => `Un processus y tourne : ${processText(blocker)}.`,
	locked: () =>
		"Le worktree est verrouillé : git worktree unlock d'abord, dans un terminal.",
	main_checkout: () => "C'est le checkout principal : il ne se supprime pas.",
	changed: () => "Le worktree a changé depuis l'aperçu.",
	busy: () => 'Une autre création ou suppression de ce worktree est en cours.',
	git_failed: () => "git n'a pas pu examiner le worktree.",
	app_not_stopped: () => "L'app de l'instance n'a pas pu être arrêtée.",
};

const KEPT_TEXTS: Record<string, string> = {
	unsaved_work: 'il contenait du travail non enregistré',
	uncommitted_changes: 'il avait des modifications non commitées',
	unreachable_commits: 'il avait des commits introuvables ailleurs',
	session: "une session l'utilisait",
	process: 'un processus y tournait',
	locked: 'il était verrouillé',
	main_checkout: "c'est le checkout principal",
	unexamined: "devslot n'avait pas pu tout vérifier",
	changed: 'il avait changé pendant la suppression',
	busy: 'une autre suppression était en cours',
	git_failed: "git n'avait pas pu l'examiner",
	app_not_stopped: "son app ne s'était pas arrêtée",
};

/** One sentence for a blocker; a code this page does not know is named. */
export function blockerSentence(blocker: Readonly<Blocker>): string {
	const code = typeof blocker.code === 'string' ? blocker.code : UNKNOWN_TEXT;
	return Object.hasOwn(BLOCKER_TEXTS, code)
		? BLOCKER_TEXTS[code](blocker)
		: `${UNKNOWN_CODE_PREFIX} (${code}).`;
}

export function keptSentence(kept: Readonly<Kept>): string {
	const code = kept.code ?? UNKNOWN_TEXT;
	const reason = Object.hasOwn(KEPT_TEXTS, code)
		? KEPT_TEXTS[code]
		: `${UNKNOWN_CODE_PREFIX} (${code})`;
	return `Gardé par devslot le ${kept.date ?? UNKNOWN_TEXT} : ${reason}.`;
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
