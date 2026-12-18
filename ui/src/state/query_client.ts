import { QueryClient, focusManager } from '@tanstack/react-query';

import { watchPageActivity } from '#state/page_activity.ts';

export function createQueryClient(): QueryClient {
	focusManager.setEventListener((setFocused) =>
		watchPageActivity(setFocused, document, window)
	);
	return new QueryClient({
		defaultOptions: {
			queries: { networkMode: 'always', retry: false },
			mutations: { networkMode: 'always' },
		},
	});
}
