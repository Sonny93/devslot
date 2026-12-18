import { useCallback, useState } from 'react';

const EMPTYING_DELAY_MS = 50;

/**
 * The words of the live region of the page. Emptied first, so that the same
 * sentence said twice is read twice.
 */
export function useAnnouncer() {
	const [message, setMessage] = useState('');
	const announce = useCallback((next: string) => {
		setMessage('');
		setTimeout(() => setMessage(next), EMPTYING_DELAY_MS);
	}, []);
	return { message, announce };
}
