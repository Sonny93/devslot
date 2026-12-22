import { type UseQueryResult, useQuery } from '@tanstack/react-query';

import { fetchRemovalPreview } from '#api.ts';
import { type PreviewOutcome, previewOutcomeOf } from '#removal/preview.ts';
import type { RemovalSubject } from '#removal/removal_subject.ts';

/** Read each time the window opens: a kept preview is never shown. */
export function usePreview({
	key,
	name,
}: Readonly<RemovalSubject>): UseQueryResult<PreviewOutcome> {
	return useQuery({
		queryKey: ['removal', key],
		queryFn: ({ signal }) => fetchRemovalPreview(key, signal),
		select: (answer) => previewOutcomeOf(name, answer),
		gcTime: 0,
		staleTime: Infinity,
		refetchOnMount: 'always',
		refetchOnWindowFocus: false,
		refetchOnReconnect: false,
	});
}
