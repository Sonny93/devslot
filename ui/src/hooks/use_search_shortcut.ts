import { type RefObject, useEffect } from 'react';

/** Ctrl K (⌘K on a Mac) focuses the search field and selects its text. */
export function useSearchShortcut(field: RefObject<HTMLInputElement | null>) {
	useEffect(() => {
		const focusOnShortcut = (event: KeyboardEvent) => {
			const isShortcut =
				(event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k';
			if (isShortcut) {
				event.preventDefault();
				field.current?.focus();
				field.current?.select();
			}
		};
		window.addEventListener('keydown', focusOnShortcut);
		return () => window.removeEventListener('keydown', focusOnShortcut);
	}, [field]);
}
