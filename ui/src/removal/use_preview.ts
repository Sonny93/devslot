import { type UseQueryResult, useQuery } from '@tanstack/react-query';

import { fetchRemovalPreview } from '#api.ts';
import { type PreviewOutcome, previewOutcomeOf } from '#removal/preview.ts';

/** Read each time the window opens: a kept preview is never shown. */
export function usePreview(name: string): UseQueryResult<PreviewOutcome> {
	return useQuery({
		queryKey: ['removal', name],
		queryFn: async ({ signal }) =>
			previewOutcomeOf(name, await fetchRemovalPreview(name, signal)),
		gcTime: 0,
		staleTime: Infinity,
		refetchOnMount: 'always',
		refetchOnWindowFocus: false,
		refetchOnReconnect: false,
	});
}
