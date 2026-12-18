import { useMutationState } from '@tanstack/react-query';

import { actionKeyOf, type RecordedOutcome } from '#actions/action_options.ts';
import type { ActionId } from '#actions/definitions.ts';

/** The action of the instance this page is waiting for. */
export function usePendingAction(name: string): ActionId | null {
	const pending = useMutationState({
		filters: {
			mutationKey: actionKeyOf(name),
			exact: true,
			status: 'pending',
		},
		select: (mutation) => mutation.state.variables as ActionId,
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
	return answered.at(-1) ?? null;
}
