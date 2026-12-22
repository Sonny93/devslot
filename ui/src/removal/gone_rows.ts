/** The list of the window for an instance whose folder is gone. */

import { i18n } from '@lingui/core';
import { msg, t } from '@lingui/core/macro';

import type { CheckRow } from '#removal/check_rows.ts';
import type { Preview, Remains } from '#removal/preview.ts';
import { blockerSentence, processText } from '#removal/sentences.ts';

const APP_STATES = {
	running: msg`running, it is stopped first`,
	stopped: msg`stopped, its unit is removed`,
	failed: msg`failed, its unit is removed`,
};

function fateRow(label: string, names: readonly string[]): CheckRow[] {
	return names.length > 0
		? [{ tone: 'fate', label, text: names.join(', ') }]
		: [];
}

function databaseNames({ shared_databases: databases }: Preview): string[] {
	return (databases ?? []).map(
		({ database, server }) => t`${database} on the shared server ${server}`
	);
}

export function remainRows(preview: Preview, remains: Remains): CheckRow[] {
	const app = remains.app ? [i18n._(APP_STATES[remains.app])] : [];
	const rows = [
		...fateRow(t`Containers`, remains.containers),
		...fateRow(t`Volumes`, remains.volumes),
		...fateRow(t`Database`, databaseNames(preview)),
		...fateRow(t`App`, app),
		...fateRow(
			t({ message: 'Stopped', context: 'processes' }),
			(preview.will_stop ?? []).map(processText)
		),
	];
	if (rows.length > 0) return rows;
	const text = t`Nothing is left but the entry in the list.`;
	return [{ tone: 'ok', label: t`OK`, text }];
}

export function goneRowsOf(preview: Readonly<Preview>): CheckRow[] {
	const folderRow: CheckRow = {
		tone: 'fate',
		label: t`Folder`,
		text: t`The folder no longer exists.`,
	};
	const blocked = preview.blockers.map((blocker): CheckRow => {
		const text =
			blocker.code === 'unexamined'
				? t`Docker or systemd did not answer: what is left is unknown.`
				: blockerSentence(blocker);
		return { tone: 'blocked', label: t`Blocks`, text };
	});
	const remains = preview.remains ? remainRows(preview, preview.remains) : [];
	return [folderRow, ...blocked, ...remains];
}
