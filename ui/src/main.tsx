import '#theme/styles.ts';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { followLanguage } from '#i18n/follow_language.ts';
import { Root } from '#root.tsx';
import { createQueryClient } from '#state/query_client.ts';
import { followColorScheme } from '#theme/color_scheme.ts';

followColorScheme(
	window.matchMedia('(prefers-color-scheme: dark)'),
	document.documentElement
);

followLanguage();

const rootElement = document.getElementById('root');

if (rootElement) {
	createRoot(rootElement).render(
		<StrictMode>
			<Root client={createQueryClient()} />
		</StrictMode>
	);
}
