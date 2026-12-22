import { t } from '@lingui/core/macro';

import {
	type Selection,
	instancesOf,
	isInTransition,
} from '#instances/instances.ts';
import type { Instance, Snapshot } from '#instances/types.ts';
import { groupsOf } from '#projects/groups.ts';

export function shownInstances(
	snapshot: Snapshot | null,
	selection: Readonly<Selection>
): Instance[] {
	return snapshot === null
		? []
		: groupsOf(snapshot, selection).flatMap((group) => group.instances);
}

/**
 * Whether something on screen, row or panel, is starting or stopping. A page
 * without the list has a `null` selection.
 */
export function showsTransition(
	snapshot: Snapshot | null,
	selection: Readonly<Selection> | null,
	selectedName: string | null
): boolean {
	const selected = instancesOf(snapshot?.listing).filter(
		(instance) => instance.name === selectedName
	);
	const rows = selection === null ? [] : shownInstances(snapshot, selection);
	return [...rows, ...selected].some(isInTransition);
}

export function emptyListText(
	instanceCount: number,
	{ filterId, query }: Readonly<Selection>
): string {
	if (instanceCount === 0) {
		return t`No instance on this machine.`;
	}
	if (filterId === 'inactive' && query === '') {
		return t`No inactive worktree: nothing to clean up here.`;
	}
	return t`No worktree matches.`;
}
