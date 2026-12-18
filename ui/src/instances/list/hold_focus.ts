/**
 * A ref for a row that a filter or a read may remove: the focus it held goes to
 * the page instead of being lost.
 */
export function holdFocus(row: HTMLElement | null) {
	if (row === null) return;
	return () => {
		if (!row.contains(document.activeElement)) return;
		queueMicrotask(() => {
			if (!row.isConnected) {
				document.querySelector<HTMLElement>('main')?.focus();
			}
		});
	};
}
