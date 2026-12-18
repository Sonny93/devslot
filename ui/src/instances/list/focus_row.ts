import { findRowName } from '#instances/list/find_row_name.ts';

/** Focus goes back to the name in the row when what opened the panel is gone. */
export function focusRow(name: string) {
	findRowName(name)?.focus();
}
