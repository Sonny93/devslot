import { useEffect, useRef } from 'react';

import { type PanelSection, usePage } from '#page/page_context.ts';

/** A ref for a section of the panel somebody may ask to see. */
export function useReveal(name: string, section: PanelSection) {
	const ref = useRef<HTMLElement>(null);
	const { reveal, forgetReveal } = usePage();
	const isAsked = reveal?.name === name && reveal.section === section;

	useEffect(() => {
		if (!isAsked) return;
		/* Once the panel, which opens, has placed the focus itself. */
		const timer = setTimeout(() => {
			ref.current?.focus();
			forgetReveal();
		}, 0);
		return () => clearTimeout(timer);
	}, [isAsked, forgetReveal]);

	return ref;
}
