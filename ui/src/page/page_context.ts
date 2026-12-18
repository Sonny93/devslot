import { createContext, useContext } from 'react';

import type { Snapshot } from '#instances/types.ts';

export type PanelSection = 'journal' | 'last_action';

/** A section of the panel somebody asked to see. */
export type Reveal = { name: string; section: PanelSection };

export type PageValue = {
	snapshot: Snapshot;
	isOffline: boolean;
	reveal: Reveal | null;
	announce: (message: string) => void;
	showSection: (name: string, section: PanelSection) => void;
	forgetReveal: () => void;
};

export const PageContext = createContext<PageValue | null>(null);

export function usePage(): PageValue {
	const page = useContext(PageContext);
	if (page === null) {
		throw new Error('usePage needs a PageContext above');
	}
	return page;
}
