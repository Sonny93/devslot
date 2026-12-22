import { plural } from '@lingui/core/macro';
import { useEffect, useRef } from 'react';

const TYPING_PAUSE_MS = 600;

function otherFoldersText(count: number): string {
	return plural(count, {
		one: '# other folder',
		other: '# other folders',
	});
}

function countText(count: number, folderCount: number): string {
	const instances = plural(count, {
		one: '# instance shown',
		other: '# instances shown',
	});
	if (folderCount === 0) return instances;
	return `${instances}, ${otherFoldersText(folderCount)}`;
}

/** Says how much is left once the filter or the search settles. */
export function useCountAnnouncement(
	{ instances, folders }: Readonly<{ instances: number; folders: number }>,
	selectionKey: string,
	announce: (message: string) => void
) {
	const saidKeyRef = useRef(selectionKey);

	useEffect(() => {
		if (saidKeyRef.current === selectionKey) return;
		const timer = setTimeout(() => {
			saidKeyRef.current = selectionKey;
			announce(countText(instances, folders));
		}, TYPING_PAUSE_MS);
		return () => clearTimeout(timer);
	}, [instances, folders, selectionKey, announce]);
}
