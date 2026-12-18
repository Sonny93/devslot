import { useEffect, useRef } from 'react';

import { pluralize } from '#format.ts';

const TYPING_PAUSE_MS = 600;

/** Says how many instances are left once the filter or the search settles. */
export function useCountAnnouncement(
	count: number,
	selectionKey: string,
	announce: (message: string) => void
) {
	const saidKeyRef = useRef(selectionKey);

	useEffect(() => {
		if (saidKeyRef.current === selectionKey) return;
		const timer = setTimeout(() => {
			saidKeyRef.current = selectionKey;
			announce(pluralize(count, 'instance affichée', 'instances affichées'));
		}, TYPING_PAUSE_MS);
		return () => clearTimeout(timer);
	}, [count, selectionKey, announce]);
}
