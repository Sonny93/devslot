import { useQuery } from '@tanstack/react-query';
import { useSyncExternalStore } from 'react';

import { fetchState } from '#api.ts';
import { readDelay, watchPageActivity } from '#state/page_activity.ts';
import { type Reading, nextReading } from '#state/reading.ts';

const STATE_KEY = ['state'] as const;

function subscribeToActivity(onChange: () => void) {
	return watchPageActivity(onChange, document, window);
}

function currentReadDelay() {
	return readDelay({
		isHidden: document.hidden,
		hasFocus: document.hasFocus(),
	});
}

/** The periodic read of the state: a failed read keeps the last one. */
export function useStateQuery() {
	const refetchInterval = useSyncExternalStore(
		subscribeToActivity,
		currentReadDelay
	);
	const query = useQuery({
		queryKey: STATE_KEY,
		queryFn: async ({ client, signal }) => {
			const answer = await fetchState(signal);
			const previous = client.getQueryData<Reading>(STATE_KEY);
			return nextReading(previous, answer, Date.now());
		},
		refetchInterval,
		refetchIntervalInBackground: true,
		refetchOnWindowFocus: 'always',
	});

	return {
		reading: query.data,
		readAgain: () => void query.refetch({ cancelRefetch: false }),
	};
}
