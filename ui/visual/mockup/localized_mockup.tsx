import { useLingui } from '@lingui/react';
import { FRENCH_UI_LABELS, Toaster, UIProvider } from '@minimalstuff/ui';

import { MockupApp } from '#ui/visual/mockup/mockup_app.tsx';
import { Strip } from '#ui/visual/mockup/strip.tsx';

/** `Root` of the interface, around the app of the mockup. */
export function LocalizedMockup() {
	const { i18n: active } = useLingui();

	return (
		<UIProvider labels={active.locale === 'fr' ? FRENCH_UI_LABELS : undefined}>
			<MockupApp />
			<Toaster position="top-center" />
			{!window.__CAPTURE__ && <Strip />}
		</UIProvider>
	);
}
