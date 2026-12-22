/** The list of the window: what was checked, then what goes and what stays. */

import { i18n } from '@lingui/core';
import { msg, plural, t } from '@lingui/core/macro';

import { unknownText } from '#format.ts';
import type { Instance } from '#instances/types.ts';
import { goneRowsOf } from '#removal/gone_rows.ts';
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

export type SharedDatabases = { server: string; names: string[] };

/** The checks of a preview: a blocker of this code means the check failed. */
const CHECKS = [
	['uncommitted_changes', msg`No uncommitted change`],
	['unreachable_commits', msg`No commit found nowhere else`],
	['session', msg`No Claude Code session inside`],
	['process', msg`No process inside`],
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
	return { tone: 'blocked', label: t`Blocks`, text: blockerSentence(blocker) };
}

function passedRow(code: string, text: string, preview: Preview): CheckRow {
	const processCount =
		(preview.will_stop?.length ?? 0) + (preview.left_running?.length ?? 0);
	const hasOthers = code === 'process' && processCount > 0;
	return {
		tone: 'ok',
		label: t`OK`,
		text: hasOthers ? t`No other program inside` : text,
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
			: [passedRow(code, i18n._(text), preview)];
	});
	const others = blockers.filter((blocker) => !isCheck(blocker.code));
	return [...checked, ...others.map(blockedRow)];
}

function branchText(branch: Preview['branch']): string {
	if (!branch) return t`Detached HEAD: no branch`;
	const name = branch.name ?? unknownText();
	return branch.will_be_deleted === true
		? t`${name} is merged: removed too`
		: t`${name} is kept (not merged, or a name that differs from the folder)`;
}

function databaseRow({ server, names }: SharedDatabases): CheckRow {
	const databases = names.join(` ${t`and`} `);
	return {
		tone: 'fate',
		label: t`Database`,
		text: plural(names.length, {
			one: `${databases} on the shared server ${server}: removed with it`,
			other: `${databases} on the shared server ${server}: removed with it`,
		}),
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
		label: t`Branch`,
		text: branchText(preview.branch),
	};
	return [
		branchRow,
		...databases.map(databaseRow),
		...processRows(
			t({ message: 'Stopped', context: 'processes' }),
			preview.will_stop
		),
		...processRows(t`Left running`, preview.left_running),
	];
}

export function checkRowsOf(
	preview: Readonly<Preview>,
	databases: SharedDatabases[]
): CheckRow[] {
	if (preview.folder === 'missing') return goneRowsOf(preview);
	const kept: CheckRow[] = preview.kept
		? [{ tone: 'fate', label: t`Kept`, text: keptSentence(preview.kept) }]
		: [];
	return [
		...checkedRows(preview),
		...(canRemove(preview) ? fateRows(preview, databases) : []),
		...kept,
	];
}

export function nothingToLoseText(preview: Readonly<Preview>): string {
	if (preview.folder === 'missing') {
		return t`Only what is listed above is deleted. The git branch is kept.`;
	}
	const nothing = t`Nothing to lose, as far as devslot knows.`;
	return preview.deletes_ignored_files
		? `${nothing} ${ignoredFilesText(preview)}`
		: nothing;
}

function ignoredFilesText({ instance }: Readonly<Preview>): string {
	return instance === null
		? t`Ignored files (.env, local databases) go with the folder.`
		: t`Ignored files (.env, local databases) go with the folder, as does the data of the instance.`;
}
