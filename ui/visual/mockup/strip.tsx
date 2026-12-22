import { useState } from 'react';

import {
	forcePartialList,
	useForcedPartialList,
} from '#ui/visual/mockup/partial_store.ts';
import { useTexts } from '#ui/visual/mockup/texts.ts';

const DARK_CLASS = 'dark';

/** The controls of the mockup itself, outside the interface. */
export function Strip() {
	const texts = useTexts();
	const isPartial = useForcedPartialList();
	const [isOpen, setIsOpen] = useState(false);
	const [isDark, setIsDark] = useState(
		() => window.matchMedia('(prefers-color-scheme: dark)').matches
	);
	const toggle = () => setIsOpen(!isOpen);
	const toggleTheme = (next: boolean) => {
		setIsDark(next);
		document.documentElement.classList.toggle(DARK_CLASS, next);
	};

	return (
		<aside className="strip" aria-label={texts.mockup} data-open={isOpen}>
			<button
				type="button"
				className="strip-toggle"
				aria-expanded={isOpen}
				onClick={toggle}
			>
				{texts.mockup}
			</button>
			<span className="strip-title">{texts.mockup}</span>
			<div className="strip-controls">
				<label>
					<input
						type="checkbox"
						role="switch"
						aria-checked={isDark}
						checked={isDark}
						onChange={(event) => toggleTheme(event.target.checked)}
					/>
					{texts.darkTheme}
				</label>
				<label>
					<input
						type="checkbox"
						checked={isPartial}
						onChange={(event) => forcePartialList(event.target.checked)}
					/>
					{texts.partialSwitch}
				</label>
			</div>
		</aside>
	);
}
