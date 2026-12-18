import { selectionFromHash } from '#route/fragment.ts';

/** Drops the address of the panel of `name`, when it is the one shown. */
export function leaveSelection(name: string) {
	if (selectionFromHash(window.location.hash) !== name) return;
	window.location.hash = '';
}
