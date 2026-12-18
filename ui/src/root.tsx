import { FRENCH_UI_LABELS, Toaster, UIProvider } from '@minimalstuff/ui';
import { type QueryClient, QueryClientProvider } from '@tanstack/react-query';

import { App } from '#app.tsx';

export function Root({ client }: Readonly<{ client: QueryClient }>) {
	return (
		<QueryClientProvider client={client}>
			<UIProvider labels={FRENCH_UI_LABELS}>
				<App />

				<Toaster position="top-center" />
			</UIProvider>
		</QueryClientProvider>
	);
}
