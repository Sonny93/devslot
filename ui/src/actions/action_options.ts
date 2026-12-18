import type { QueryClient } from '@tanstack/react-query';

import type { ActionId } from '#actions/definitions.ts';
import { type Outcome, outcomeOf } from '#actions/outcome.ts';
import { postAction } from '#api.ts';
import { STATE_KEY } from '#state/state_query.ts';

export const ACTION_KEY = ['action'] as const;

export type RecordedOutcome = Outcome & { at: number };

export function actionKeyOf(name: string) {
	return [...ACTION_KEY, name] as const;
}

/** Only the last action of an instance is kept, until the page is reloaded. */
function forgetEarlierActions(client: QueryClient, name: string) {
	const cache = client.getMutationCache();
	const mutationKey = actionKeyOf(name);
	for (const earlier of cache.findAll({ mutationKey, exact: true })) {
		if (earlier.state.status !== 'pending') cache.remove(earlier);
	}
}

/**
 * An action of an instance. A read started before the action never replaces
 * what it changed, and the instance stays pending until the state is read
 * again. Every callback lives here, so it runs even once the button is gone.
 */
export function instanceActionOptions(
	client: QueryClient,
	name: string,
	report: (outcome: RecordedOutcome) => void
) {
	return {
		mutationKey: actionKeyOf(name),
		gcTime: Infinity,
		mutationFn: async (actionId: ActionId): Promise<RecordedOutcome> => {
			const answer = await postAction(name, actionId);
			return { ...outcomeOf(actionId, name, answer), at: Date.now() };
		},
		onMutate: () => client.cancelQueries({ queryKey: STATE_KEY }),
		onSuccess: report,
		onSettled: async () => {
			forgetEarlierActions(client, name);
			await client.cancelQueries({ queryKey: STATE_KEY });
			await client.invalidateQueries({ queryKey: STATE_KEY });
		},
	};
}
