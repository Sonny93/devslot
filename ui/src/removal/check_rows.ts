/** The list of the window: what was checked, then what goes and what stays. */

import { UNKNOWN_TEXT } from '#format.ts';
import type { Instance } from '#instances/types.ts';
import { type Preview, canRemove } from '#removal/preview.ts';
import {
	type Blocker,
	type ReportedProcess,
	blockerSentence,
	keptSentence,
	processText,
} from '#removal/sentences.ts';

export type CheckRow = {
	tone: 'ok' | 'blocked' | 'fate';
	label: string;
	text: string;
};

type SharedDatabases = { server: string; names: string[] };

/** The checks of a preview: a blocker of this code means the check failed. */
const CHECKS = [
	['uncommitted_changes', 'Aucune modification non commitée'],
	['unreachable_commits', 'Aucun commit introuvable ailleurs'],
	['session', 'Aucune session Claude Code dedans'],
	['process', 'Aucun processus dedans'],
] as const;

function isCheck(code: unknown): boolean {
	return CHECKS.some(([checked]) => checked === code);
}

/**
 * The preview does not list the shared databases (contract v1): they are those
 * the ports of the instance name.
 */
export function sharedDatabasesOf({
	ports,
}: Readonly<Instance>): SharedDatabases[] {
	const servers = new Map<string, Set<string>>();
	for (const { shared } of ports) {
		if (!shared?.database) continue;
		const names = servers.get(shared.server) ?? new Set();
		names.add(shared.database);
		if (shared.test_database) names.add(shared.test_database);
		servers.set(shared.server, names);
	}
	return [...servers].map(([server, names]) => ({
		server,
		names: [...names],
	}));
}

function blockedRow(blocker: Readonly<Blocker>): CheckRow {
	return { tone: 'blocked', label: 'Bloque', text: blockerSentence(blocker) };
}

function passedRow(code: string, text: string, preview: Preview): CheckRow {
	const processCount =
		(preview.will_stop?.length ?? 0) + (preview.left_running?.length ?? 0);
	const hasOthers = code === 'process' && processCount > 0;
	return {
		tone: 'ok',
		label: 'OK',
		text: hasOthers ? 'Aucun autre programme dedans' : text,
	};
}

/** A check is only said to pass when devslot could examine everything. */
function checkedRows(preview: Readonly<Preview>): CheckRow[] {
	const { blockers } = preview;
	const isFullyExamined = blockers.every(
		({ code }) => isCheck(code) || code === 'locked'
	);
	if (!isFullyExamined) return blockers.map(blockedRow);
	const checked = CHECKS.flatMap(([code, text]) => {
		const failed = blockers.filter((blocker) => blocker.code === code);
		return failed.length > 0
			? failed.map(blockedRow)
			: [passedRow(code, text, preview)];
	});
	const others = blockers.filter((blocker) => !isCheck(blocker.code));
	return [...checked, ...others.map(blockedRow)];
}

function branchText(branch: Preview['branch']): string {
	if (!branch) return 'Tête détachée : aucune branche';
	const name = branch.name ?? UNKNOWN_TEXT;
	return branch.will_be_deleted === true
		? `${name} est fusionnée : supprimée aussi`
		: `${name} est gardée (non fusionnée, ou nom différent du dossier)`;
}

function databaseRow({ server, names }: SharedDatabases): CheckRow {
	const fate = names.length > 1 ? 'supprimées' : 'supprimée';
	return {
		tone: 'fate',
		label: 'Base',
		text: `${names.join(' et ')} sur le serveur partagé ${server} : ${fate} avec lui`,
	};
}

function processRows(
	label: string,
	processes: ReportedProcess[] | undefined
): CheckRow[] {
	return processes?.length
		? [{ tone: 'fate', label, text: processes.map(processText).join(', ') }]
		: [];
}

/** What goes and what stays, said only for a removal that can happen. */
function fateRows(preview: Preview, databases: SharedDatabases[]): CheckRow[] {
	const branchRow: CheckRow = {
		tone: 'fate',
		label: 'Branche',
		text: branchText(preview.branch),
	};
	return [
		branchRow,
		...databases.map(databaseRow),
		...processRows('Arrêtés', preview.will_stop),
		...processRows('Laissés', preview.left_running),
	];
}

export function checkRowsOf(
	preview: Readonly<Preview>,
	databases: SharedDatabases[]
): CheckRow[] {
	const kept: CheckRow[] = preview.kept
		? [{ tone: 'fate', label: 'Gardé', text: keptSentence(preview.kept) }]
		: [];
	return [
		...checkedRows(preview),
		...(canRemove(preview) ? fateRows(preview, databases) : []),
		...kept,
	];
}

export function nothingToLoseText(preview: Readonly<Preview>): string {
	const nothing = "Rien à perdre d'après devslot.";
	return preview.deletes_ignored_files
		? `${nothing} Les fichiers ignorés (.env, bases locales) partent avec le dossier, ainsi que les données de l'instance.`
		: nothing;
}
