import { type RefObject, useEffect } from 'react';

const SCROLL_KEYS = new Set([
	'ArrowDown',
	'ArrowUp',
	'PageDown',
	'PageUp',
	'Home',
	'End',
	' ',
]);

/**
 * The window does not scroll: a scroll key pressed while nothing has the focus
 * goes to the column, which the browser then scrolls on this same keystroke.
 */
export function useScrollKeys(columnRef: RefObject<HTMLElement | null>) {
	useEffect(() => {
		const handleKeyDown = (event: KeyboardEvent) => {
			const isModified = event.ctrlKey || event.metaKey || event.altKey;
			if (event.target !== document.body || isModified) return;
			if (SCROLL_KEYS.has(event.key)) {
				columnRef.current?.focus({ preventScroll: true });
			}
		};
		document.addEventListener('keydown', handleKeyDown);
		return () => document.removeEventListener('keydown', handleKeyDown);
	}, [columnRef]);
}
