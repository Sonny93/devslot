import { type RefObject, useState } from 'react';

import { findRowName } from '#instances/list/find_row_name.ts';
import type { PageName } from '#route/fragment.ts';

type SwitchedReturnFocusInputs = {
	selectedName: string | null;
	shownName: string | undefined;
	page: PageName;
	mainRef: RefObject<HTMLElement | null>;
};

/**
 * Where the focus goes when the panel closes, `undefined` for what opened it.
 * A panel which replaced another one was not opened by what had the focus then:
 * it gives it to the row of its instance, or to the page. So does one opened
 * from the Services page, which left with its link.
 */
export function useSwitchedReturnFocus({
	selectedName,
	shownName,
	page,
	mainRef,
}: Readonly<SwitchedReturnFocusInputs>):
	| RefObject<HTMLElement | null>
	| undefined {
	const [selection, setSelection] = useState({
		name: selectedName,
		page,
		isSwitched: false,
	});
	if (selectedName !== selection.name || page !== selection.page) {
		const isClosing = selectedName === null;
		const isOpenerGone =
			selection.name !== null || selection.page === 'services';
		setSelection({
			name: selectedName,
			page,
			isSwitched: isClosing ? selection.isSwitched : isOpenerGone,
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
