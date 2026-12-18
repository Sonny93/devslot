import { blockedByOf } from '#actions/availability.ts';
import { pendingLabelOf } from '#actions/definitions.ts';
import { usePendingAction } from '#actions/use_action_history.ts';
import { useInstanceAction } from '#actions/use_instance_action.ts';
import { usePage } from '#page/page_context.ts';

/** What the row and the panel of an instance need to act on it. */
export function useInstanceControls(name: string) {
	const { snapshot, isOffline } = usePage();
	const pending = usePendingAction(name);
	const run = useInstanceAction(name);
	const blockedBy = blockedByOf(name, {
		isOffline,
		isPending: pending !== null,
		runningActions: snapshot.actions,
	});
	return {
		blockedBy,
		pendingLabel: pending === null ? null : pendingLabelOf(pending),
		run,
	};
}
