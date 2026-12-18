import { useEffect, useState } from 'react';

const FILLING_DELAY_MS = 50;

/**
 * `message`, a moment late: a live region that arrives with its words in it
 * is usually not read.
 */
export function useLateMessage(message: string): string {
	const [shownMessage, setShownMessage] = useState('');
	useEffect(() => {
		const filling = setTimeout(
			() => setShownMessage(message),
			FILLING_DELAY_MS
		);
		return () => clearTimeout(filling);
	}, [message]);
	return shownMessage;
}
