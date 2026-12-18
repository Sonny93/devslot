/** Focus goes back to the name in the row when what opened the panel is gone. */
export function focusRow(name: string) {
	document
		.querySelector<HTMLElement>(`[data-row-name="${CSS.escape(name)}"]`)
		?.focus();
}
