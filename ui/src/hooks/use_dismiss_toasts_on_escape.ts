import { toast } from '@minimalstuff/ui';
import { useEffect } from 'react';

const SIDE_PANEL = '[data-ms-slot="side-panel"]';

function isLeftToTheToasts(event: KeyboardEvent): boolean {
	const target = event.target instanceof Element ? event.target : null;
	return (
		event.key === 'Escape' &&
		!event.defaultPrevented &&
		!event.isComposing &&
		!target?.closest(SIDE_PANEL)
	);
}

function dismissToasts(event: KeyboardEvent) {
	if (isLeftToTheToasts(event)) toast.dismiss();
}

/**
 * A toast which stays may hide the focused control on a narrow screen: Escape
 * takes the toasts away from anywhere. The menu and the panel have the key
 * first, and what a toast said stays in its row.
 */
export function useDismissToastsOnEscape() {
	useEffect(() => {
		window.addEventListener('keydown', dismissToasts);
		return () => window.removeEventListener('keydown', dismissToasts);
	}, []);
}
