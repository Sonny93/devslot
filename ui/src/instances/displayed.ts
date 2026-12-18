import {
	type Selection,
	instancesOf,
	isInTransition,
	visibleInstances,
} from '#instances/instances.ts';
import type { Instance, Snapshot } from '#instances/types.ts';

export function shownInstances(
	snapshot: Snapshot | null,
	selection: Readonly<Selection>
): Instance[] {
	return snapshot === null
		? []
		: visibleInstances(
				instancesOf(snapshot.listing),
				selection,
				snapshot.read_at
			);
}

/** Whether something on screen, row or panel, is starting or stopping. */
export function showsTransition(
	snapshot: Snapshot | null,
	selection: Readonly<Selection>,
	selectedName: string | null
): boolean {
	const selected = instancesOf(snapshot?.listing).filter(
		(instance) => instance.name === selectedName
	);
	return [...shownInstances(snapshot, selection), ...selected].some(
		isInTransition
	);
}

export function emptyListText(
	instanceCount: number,
	{ filterId, query }: Readonly<Selection>
): string {
	if (instanceCount === 0) {
		return 'Aucune instance sur cette machine.';
	}
	if (filterId === 'inactive' && query === '') {
		return 'Aucun worktree inactif : rien à nettoyer ici.';
	}
	return 'Aucun worktree ne correspond.';
}
