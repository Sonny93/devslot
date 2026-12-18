import { i18n } from '@lingui/core';
import { useCallback, useEffect, useState } from 'react';

const EMPTYING_DELAY_MS = 50;

/**
 * The words of the live region of the page. Emptied first, so that the same
 * sentence said twice is read twice, and when the language changes, since the
 * sentence stays in the previous one.
 */
export function useAnnouncer() {
	const [message, setMessage] = useState('');
	useEffect(() => i18n.on('change', () => setMessage('')), []);
	const announce = useCallback((next: string) => {
		setMessage('');
		setTimeout(() => setMessage(next), EMPTYING_DELAY_MS);
	}, []);
	return { message, announce };
}
