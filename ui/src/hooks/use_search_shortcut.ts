import { type RefObject, useEffect } from 'react';

const OPEN_MODAL_SELECTOR = '[aria-modal="true"][data-state="open"]';

/** Ctrl K (⌘K on a Mac) focuses the search field and selects its text. */
export function useSearchShortcut(field: RefObject<HTMLInputElement | null>) {
	useEffect(() => {
		const focusOnShortcut = (event: KeyboardEvent) => {
			const isShortcut =
				(event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k';
			if (isShortcut && !document.querySelector(OPEN_MODAL_SELECTOR)) {
				event.preventDefault();
				field.current?.focus();
				field.current?.select();
			}
		};
		window.addEventListener('keydown', focusOnShortcut);
		return () => window.removeEventListener('keydown', focusOnShortcut);
	}, [field]);
}
