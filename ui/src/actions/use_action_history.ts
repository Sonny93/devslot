import { useMutationState } from '@tanstack/react-query';

import { actionKeyOf, type RecordedOutcome } from '#actions/action_options.ts';
import type { ActionId, PendingId } from '#actions/definitions.ts';

/** The action of the instance this page is waiting for. */
export function usePendingAction(name: string): PendingId | null {
	const pending = useMutationState({
		filters: {
			mutationKey: actionKeyOf(name),
			exact: true,
			status: 'pending',
		},
		/* The variables of an action are its id, those of a removal an object. */
		select: (mutation): PendingId => {
			const { variables } = mutation.state;
			return typeof variables === 'string' ? (variables as ActionId) : 'remove';
		},
	});
	return pending.at(-1) ?? null;
}

/** The last result of an action on the instance, until the page is reloaded. */
export function useLastAction(name: string): RecordedOutcome | null {
	const answered = useMutationState({
		filters: {
			mutationKey: actionKeyOf(name),
			exact: true,
			status: 'success',
		},
		select: (mutation) => mutation.state.data as RecordedOutcome,
	});
	const last = answered.at(-1);
	return last && !last.isInstanceGone ? last : null;
}
