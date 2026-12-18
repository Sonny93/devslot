const DARK_CLASS = 'dark';

type ColorSchemeQuery = EventTarget & { matches: boolean };

/** Keeps the `dark` class of the library in step with the system setting. */
export function followColorScheme(
	darkScheme: ColorSchemeQuery,
	root: { classList: Pick<DOMTokenList, 'toggle'> }
): void {
	const apply = () => root.classList.toggle(DARK_CLASS, darkScheme.matches);
	darkScheme.addEventListener('change', apply);
	apply();
}
