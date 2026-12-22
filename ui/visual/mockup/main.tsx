import '#theme/styles.ts';
import '#ui/visual/mockup/mockup.css';

import { i18n } from '@lingui/core';
import { I18nProvider } from '@lingui/react';
import { QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { followLanguage } from '#i18n/follow_language.ts';
import { createQueryClient } from '#state/query_client.ts';
import { followColorScheme } from '#theme/color_scheme.ts';
import { layoutDefects } from '#ui/visual/layout_checks.ts';
import { LocalizedMockup } from '#ui/visual/mockup/localized_mockup.tsx';

followColorScheme(
	window.matchMedia('(prefers-color-scheme: dark)'),
	document.documentElement
);
followLanguage();
window.__layoutDefects = () => layoutDefects(document.body);

const rootElement = document.getElementById('root');

if (rootElement) {
	createRoot(rootElement).render(
		<StrictMode>
			<QueryClientProvider client={createQueryClient()}>
				<I18nProvider i18n={i18n}>
					<LocalizedMockup />
				</I18nProvider>
			</QueryClientProvider>
		</StrictMode>
	);
}
