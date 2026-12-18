import { useCallback, useState } from 'react';

import type { Snapshot } from '#instances/types.ts';
import type { PageValue, PanelSection, Reveal } from '#page/page_context.ts';
import { hashForSelection } from '#route/fragment.ts';

type PageInputs = {
	snapshot: Snapshot | null;
	isOffline: boolean;
	announce: (message: string) => void;
};

/** `null` until a first read succeeds: nothing to act on. */
export function usePageValue({
	snapshot,
	isOffline,
	announce,
}: Readonly<PageInputs>): PageValue | null {
	const [reveal, setReveal] = useState<Reveal | null>(null);
	const forgetReveal = useCallback(() => setReveal(null), []);
	const showSection = useCallback((name: string, section: PanelSection) => {
		window.location.hash = hashForSelection(name);
		setReveal({ name, section });
	}, []);

	return snapshot === null
		? null
		: {
				snapshot,
				isOffline,
				reveal,
				announce,
				showSection,
				forgetReveal,
			};
}
