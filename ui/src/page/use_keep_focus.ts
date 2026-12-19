import { useCallback, useRef } from 'react';

const AREAS = '.panel-actions, .row';

/** The first control left in the area, else the title of the panel. */
function findStandIn(area: HTMLElement): HTMLElement | null {
	const control = area.querySelector<HTMLElement>('button, a[href]');
	return control ?? area.closest('aside')?.querySelector('h2') ?? null;
}

/**
 * A ref for a control that may be swapped for another element, a button for a
 * link: the focus it held goes to what replaces it. When nothing does, it goes
 * to what is left beside it, and is not claimed again later.
 */
export function useKeepFocus() {
	const hadFocusRef = useRef(false);
	return useCallback((node: HTMLElement | null) => {
		if (node === null) return;
		const area = node.closest<HTMLElement>(AREAS);
		if (hadFocusRef.current) {
			hadFocusRef.current = false;
			node.focus();
		}
		return () => {
			hadFocusRef.current = document.activeElement === node;
			/* Once the commit is over, so a replacement has had its turn. */
			queueMicrotask(() => {
				if (!hadFocusRef.current) return;
				hadFocusRef.current = false;
				if (area?.isConnected) findStandIn(area)?.focus();
			});
		};
	}, []);
}

/**
 * A ref for a part of the panel that may disappear: the focus it held goes to
 * the title of the panel.
 */
export function useFocusTitleOnRemoval() {
	return useCallback((node: HTMLElement | null) => {
		if (node === null) return;
		const panel = node.closest('aside');
		return () => {
			if (!node.contains(document.activeElement)) return;
			queueMicrotask(() => panel?.querySelector('h2')?.focus());
		};
	}, []);
}
