import { toast } from '@minimalstuff/ui';
import { useEffect } from 'react';

const SIDE_PANEL = '[data-ms-slot="side-panel"]';
const TOAST = '[data-ms-slot="toaster-item"]';

function isUnhandledEscape(event: KeyboardEvent): boolean {
	return (
		event.key === 'Escape' && !event.defaultPrevented && !event.isComposing
	);
}

function overlaps(first: DOMRect, second: DOMRect): boolean {
	return (
		first.left < second.right &&
		second.left < first.right &&
		first.top < second.bottom &&
		second.top < first.bottom
	);
}

function isUnderAToast(element: Element): boolean {
	const box = element.getBoundingClientRect();
	return [...document.querySelectorAll(TOAST)].some((shown) =>
		overlaps(shown.getBoundingClientRect(), box)
	);
}

function panelTargetOf(event: KeyboardEvent): Element | null {
	const target = event.target instanceof Element ? event.target : null;
	return target?.closest(SIDE_PANEL) ? target : null;
}

/** Before the panel closes, which would leave the toast where it is. */
function uncoverThePanel(event: KeyboardEvent) {
	const target = panelTargetOf(event);
	if (!target || !isUnhandledEscape(event) || !isUnderAToast(target)) return;
	event.preventDefault();
	toast.dismiss();
}

/** After the menu has had the key. */
function dismissToasts(event: KeyboardEvent) {
	if (isUnhandledEscape(event) && !panelTargetOf(event)) toast.dismiss();
}

/**
 * A toast which stays may hide the focused control on a narrow screen: Escape
 * takes the toasts away. The menu has the key first, and so has the panel
 * unless a toast covers its focused control. What a toast said stays in its row.
 */
export function useDismissToastsOnEscape() {
	useEffect(() => {
		window.addEventListener('keydown', uncoverThePanel, { capture: true });
		window.addEventListener('keydown', dismissToasts);
		return () => {
			window.removeEventListener('keydown', uncoverThePanel, { capture: true });
			window.removeEventListener('keydown', dismissToasts);
		};
	}, []);
}
