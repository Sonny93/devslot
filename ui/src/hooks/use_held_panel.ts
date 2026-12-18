import { useState } from 'react';

import type { Instance } from '#instances/types.ts';

type HeldPanel = {
	instance: Instance;
	/** Selected by the address the page was loaded with. */
	isFromLoad: boolean;
};

/**
 * The last selected instance, kept after it is deselected so that the panel
 * closes (and gives the focus back) instead of unmounting while open.
 */
export function useHeldPanel(
	selected: Instance | undefined,
	isFromLoad: boolean
): HeldPanel | undefined {
	const [held, setHeld] = useState<HeldPanel>();
	const isStale =
		selected !== undefined &&
		(held?.instance !== selected || held.isFromLoad !== isFromLoad);
	if (isStale) {
		setHeld({ instance: selected, isFromLoad });
	}
	return held;
}
