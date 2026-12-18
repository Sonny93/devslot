import { hashForSelection, selectionFromHash } from '#route/fragment.ts';
import { useLocationHash } from '#route/use_location_hash.ts';

/** Whether the panel shows this instance, and the way to open or close it. */
export function useRowSelection(name: string) {
	const isSelected = selectionFromHash(useLocationHash()) === name;
	const toggle = () => {
		window.location.hash = isSelected ? '' : hashForSelection(name);
	};
	return { isSelected, toggle };
}
