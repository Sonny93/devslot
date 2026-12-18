import { useCallback, useRef } from 'react';

/**
 * A ref for a control that may be swapped for another element, a button for a
 * link: the focus it held goes to what replaces it.
 */
export function useKeepFocus() {
	const hadFocusRef = useRef(false);
	return useCallback((node: HTMLElement | null) => {
		if (node === null) return;
		if (hadFocusRef.current) {
			hadFocusRef.current = false;
			node.focus();
		}
		return () => {
			hadFocusRef.current = document.activeElement === node;
		};
	}, []);
}
