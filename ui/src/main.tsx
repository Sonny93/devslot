import '@minimalstuff/ui/style.css';

import { FRENCH_UI_LABELS, UIProvider } from '@minimalstuff/ui';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { Shell } from '#shell.tsx';

const rootElement = document.getElementById('root');

if (rootElement) {
	createRoot(rootElement).render(
		<StrictMode>
			<UIProvider labels={FRENCH_UI_LABELS}>
				<Shell />
			</UIProvider>
		</StrictMode>
	);
}
