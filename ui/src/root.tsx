import { i18n } from '@lingui/core';
import { I18nProvider, useLingui } from '@lingui/react';
import { FRENCH_UI_LABELS, Toaster, UIProvider } from '@minimalstuff/ui';
import { type QueryClient, QueryClientProvider } from '@tanstack/react-query';

import { App } from '#app.tsx';

/** Everything under it is rendered again when the language changes. */
function LocalizedInterface() {
	const { i18n: active } = useLingui();

	return (
		<UIProvider labels={active.locale === 'fr' ? FRENCH_UI_LABELS : undefined}>
			<App />

			<Toaster position="top-center" />
		</UIProvider>
	);
}

export function Root({ client }: Readonly<{ client: QueryClient }>) {
	return (
		<QueryClientProvider client={client}>
			<I18nProvider i18n={i18n}>
				<LocalizedInterface />
			</I18nProvider>
		</QueryClientProvider>
	);
}
