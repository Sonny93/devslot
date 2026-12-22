/** The list of the window for a leftover, a folder git does not know. */

import { plural, t } from '@lingui/core/macro';

import type { CheckRow } from '#removal/check_rows.ts';
import { remainRows } from '#removal/gone_rows.ts';
import { type Preview, canRemove } from '#removal/preview.ts';
import { type Blocker, blockerSentence } from '#removal/sentences.ts';

function checkedRows(): CheckRow[] {
	const checks = [
		t`No file in the folder`,
		t`No Claude Code session inside`,
		t`No process inside`,
	];
	return checks.map((text) => ({ tone: 'ok', label: t`OK`, text }));
}

function folderRows({ empty_folders: count }: Readonly<Preview>): CheckRow[] {
	if (count === undefined) return [];
	const text = plural(count, {
		one: '# empty folder removed',
		other: '# empty folders removed',
	});
	return [{ tone: 'fate', label: t`Folder`, text }];
}

/** What goes with the data of the instance the folder still has. */
function instanceRows(preview: Readonly<Preview>): CheckRow[] {
	return preview.instance && preview.remains
		? remainRows(preview, preview.remains)
		: [];
}

function blockedText(blocker: Readonly<Blocker>): string {
	return blocker.code === 'unexamined'
		? t`devslot could not check everything: what this folder holds is unknown.`
		: blockerSentence(blocker);
}

export function leftoverRowsOf(preview: Readonly<Preview>): CheckRow[] {
	if (!canRemove(preview)) {
		return preview.blockers.map((blocker) => ({
			tone: 'blocked',
			label: t`Blocks`,
			text: blockedText(blocker),
		}));
	}
	return [
		...checkedRows(),
		...folderRows(preview),
		...instanceRows(preview),
		{ tone: 'fate', label: t`Kept`, text: t`Git branches and everything else` },
	];
}
