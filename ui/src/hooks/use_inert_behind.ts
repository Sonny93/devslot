import { type RefObject, useEffect } from 'react';

const COVERED_SELECTOR = ':scope > header, :scope > .shell-body > :not(aside)';
const PANEL_CONTROL_SELECTOR = 'aside button';

/**
 * Takes the header and the page out of reach while the panel lies over them,
 * so focus never lands behind it. An effect and not a JSX attribute: the panel
 * has to read what opened it before that element is blurred, and the cleanup
 * runs before the panel gives the focus back.
 */
export function useInertBehind(
	shell: RefObject<HTMLElement | null>,
	isCovered: boolean,
	isNarrow: boolean
) {
	useEffect(() => {
		if (!isCovered) return;
		const covered = [
			...(shell.current?.querySelectorAll<HTMLElement>(COVERED_SELECTOR) ?? []),
		];
		const isAboutToLoseFocus = covered.some((element) =>
			element.contains(document.activeElement)
		);
		if (isAboutToLoseFocus) {
			shell.current
				?.querySelector<HTMLElement>(PANEL_CONTROL_SELECTOR)
				?.focus();
		}
		for (const element of covered) element.inert = true;
		return () => {
			for (const element of covered) element.inert = false;
		};
	}, [shell, isCovered, isNarrow]);
}
