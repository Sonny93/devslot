import { useQuery } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';

import { fetchLogs } from '#api.ts';
import { logOutcomeOf } from '#logs/logs.ts';
import { usePage } from '#page/page_context.ts';

/**
 * The journal of an app: read when the panel opens and on « Relire », never by
 * the periodic read.
 */
export function useJournal(name: string, isEnabled: boolean) {
	const { announce } = usePage();
	const query = useQuery({
		queryKey: ['logs', name],
		queryFn: async ({ signal }) =>
			logOutcomeOf(name, await fetchLogs(name, signal)),
		enabled: isEnabled,
		staleTime: Infinity,
		gcTime: 0,
		refetchOnWindowFocus: false,
		refetchOnReconnect: false,
	});
	const hasReadRef = useRef(false);
	const { dataUpdatedAt } = query;

	const failure = query.data?.kind === 'error' ? query.data.message : null;

	useEffect(() => {
		if (dataUpdatedAt === 0) return;
		if (failure !== null) {
			announce(failure);
			return;
		}
		announce(hasReadRef.current ? 'Journal relu' : 'Journal lu');
		hasReadRef.current = true;
	}, [dataUpdatedAt, failure, announce]);

	return {
		journal: query.data,
		readAt: dataUpdatedAt,
		isReading: query.isFetching,
		readAgain: () => void query.refetch({ cancelRefetch: false }),
	};
}
