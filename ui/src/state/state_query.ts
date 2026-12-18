import { queryOptions } from '@tanstack/react-query';

import { fetchState } from '#api.ts';
import { type Reading, nextReading } from '#state/reading.ts';

export const STATE_KEY = ['state'] as const;

/** The read of the state: a failed one keeps the last state read. */
export const stateQueryOptions = queryOptions({
	queryKey: STATE_KEY,
	queryFn: async ({ client, signal }): Promise<Reading> => {
		const answer = await fetchState(signal);
		const previous = client.getQueryData<Reading>(STATE_KEY);
		return nextReading(previous, answer, Date.now());
	},
});
