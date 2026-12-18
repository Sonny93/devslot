import type { QueryClient } from '@tanstack/react-query';

import type { ActionId } from '#actions/definitions.ts';
import {
	type ActionTarget,
	type Outcome,
	outcomeOf,
} from '#actions/outcome.ts';
import { postAction } from '#api.ts';
import { instancesOf } from '#instances/instances.ts';
import { STATE_KEY, stateQueryOptions } from '#state/state_query.ts';

export const ACTION_KEY = ['action'] as const;

export type RecordedOutcome = {
	/** Built at each call: its texts follow the language of the page. */
	outcomeNow: () => Outcome;
	at: number;
	/** Nothing is left to show it on: another worktree may take the name. */
	isInstanceGone?: boolean;
};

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

function countEndedReads(client: QueryClient): number {
	const read = client.getQueryState(STATE_KEY);
	return read === undefined ? 0 : read.dataUpdateCount + read.errorUpdateCount;
}

/** Reads until a read ends: another action cancels the one running. */
async function readStateAfterAnswer(client: QueryClient) {
	const filters = { queryKey: STATE_KEY };
	await client.cancelQueries(filters);
	const endedBefore = countEndedReads(client);
	await client.invalidateQueries(filters);
	while (client.getQueryState(STATE_KEY) !== undefined) {
		if (countEndedReads(client) > endedBefore) return;
		// oxlint-disable-next-line no-await-in-loop -- one read at a time, on purpose
		await client.refetchQueries(filters, { cancelRefetch: false });
	}
}

/**
 * A request that changes an instance. A read started before it never replaces
 * what it changed, and the instance stays pending until the state is read
 * again. Every callback lives here, so it runs even once its control is gone.
 */
export function instanceMutationOptions<
	TVariables,
	TRecorded extends RecordedOutcome,
>(
	client: QueryClient,
	name: string,
	run: (variables: TVariables) => Promise<TRecorded>,
	report: (outcome: TRecorded) => void
) {
	return {
		mutationKey: actionKeyOf(name),
		gcTime: Infinity,
		mutationFn: run,
		onMutate: () => client.cancelQueries({ queryKey: STATE_KEY }),
		onSuccess: report,
		onSettled: async () => {
			forgetEarlierActions(client, name);
			await readStateAfterAnswer(client);
		},
	};
}

/** Read before the request: the answer may come once the instance is gone. */
function targetOf(client: QueryClient, name: string): ActionTarget {
	const listing = client.getQueryData(stateQueryOptions.queryKey)?.snapshot
		?.listing;
	const instance = instancesOf(listing).find((listed) => listed.name === name);
	return instance !== undefined && instance.app === undefined
		? 'services'
		: 'app';
}

export function instanceActionOptions(
	client: QueryClient,
	name: string,
	report: (outcome: RecordedOutcome) => void
) {
	const run = async (actionId: ActionId): Promise<RecordedOutcome> => {
		const target = targetOf(client, name);
		const answer = await postAction(name, actionId);
		const outcomeNow = () => outcomeOf(actionId, name, answer, target);
		return { outcomeNow, at: Date.now() };
	};
	return instanceMutationOptions(client, name, run, report);
}
