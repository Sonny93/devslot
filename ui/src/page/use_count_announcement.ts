import { plural } from '@lingui/core/macro';
import { useEffect, useRef } from 'react';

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
			announce(
				plural(count, {
					one: '# instance shown',
					other: '# instances shown',
				})
			);
		}, TYPING_PAUSE_MS);
		return () => clearTimeout(timer);
	}, [count, selectionKey, announce]);
}
