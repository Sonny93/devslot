import { useIsMutating, useQuery } from '@tanstack/react-query';
import { useSyncExternalStore } from 'react';

import { ACTION_KEY } from '#actions/action_options.ts';
import type { Snapshot } from '#instances/types.ts';
import { readDelay, watchPageActivity } from '#state/page_activity.ts';
import type { Reading } from '#state/reading.ts';
import { stateQueryOptions } from '#state/state_query.ts';

type UseStateQueryReturn = {
	reading: Reading | undefined;
	readAgain: () => void;
};

function subscribeToActivity(onChange: () => void) {
	return watchPageActivity(onChange, document, window);
}

function activityKey() {
	return `${document.hidden}:${document.hasFocus()}`;
}

/**
 * The periodic read of the state, faster while something displayed is starting
 * or stopping. The next read is counted from the end of the previous one.
 */
export function useStateQuery(
	showsTransition: (snapshot: Snapshot | null) => boolean
): UseStateQueryReturn {
	useSyncExternalStore(subscribeToActivity, activityKey);
	const isActing = useIsMutating({ mutationKey: ACTION_KEY }) > 0;
	const query = useQuery({
		...stateQueryOptions,
		refetchInterval: ({ state }) =>
			readDelay({
				isHidden: document.hidden,
				hasFocus: document.hasFocus(),
				isInTransition:
					isActing || showsTransition(state.data?.snapshot ?? null),
			}),
		refetchIntervalInBackground: true,
		refetchOnWindowFocus: 'always',
	});

	return {
		reading: query.data,
		readAgain: () => void query.refetch({ cancelRefetch: false }),
	};
}
