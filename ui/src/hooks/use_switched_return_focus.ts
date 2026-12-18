import { type RefObject, useState } from 'react';

import { findRowName } from '#instances/list/find_row_name.ts';

type SwitchedReturnFocusInputs = {
	selectedName: string | null;
	shownName: string | undefined;
	mainRef: RefObject<HTMLElement | null>;
};

/**
 * Where the focus goes when the panel closes, `undefined` for what opened it.
 * A panel which replaced another one was not opened by what had the focus then:
 * it gives it to the row of its instance, or to the page.
 */
export function useSwitchedReturnFocus({
	selectedName,
	shownName,
	mainRef,
}: Readonly<SwitchedReturnFocusInputs>):
	| RefObject<HTMLElement | null>
	| undefined {
	const [selection, setSelection] = useState({
		name: selectedName,
		isSwitched: false,
	});
	if (selectedName !== selection.name) {
		const isClosing = selectedName === null;
		setSelection({
			name: selectedName,
			isSwitched: isClosing ? selection.isSwitched : selection.name !== null,
		});
	}
	if (!selection.isSwitched || shownName === undefined) {
		return undefined;
	}
	return {
		get current() {
			return findRowName(shownName) ?? mainRef.current;
		},
	};
}
