/** The button which names the instance in the list, `null` when filtered out. */
export function findRowName(name: string): HTMLElement | null {
	return document.querySelector<HTMLElement>(
		`[data-row-name="${CSS.escape(name)}"]`
	);
}
