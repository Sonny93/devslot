const FOCUSED_DELAY_MS = 5000;
const UNFOCUSED_DELAY_MS = 30_000;
const TRANSITION_DELAY_MS = 1000;

type Activity = {
	isHidden: boolean;
	hasFocus: boolean;
	/** An instance is starting or stopping, or an action of the page runs. */
	isInTransition?: boolean;
};

/** The time between two reads of the state, or `false` for no read at all. */
export function readDelay({
	isHidden,
	hasFocus,
	isInTransition = false,
}: Readonly<Activity>): number | false {
	if (isHidden) {
		return false;
	}
	if (isInTransition) {
		return TRANSITION_DELAY_MS;
	}
	return hasFocus ? FOCUSED_DELAY_MS : UNFOCUSED_DELAY_MS;
}

/**
 * Reports `true` when the page becomes visible or takes the focus, which makes
 * the query client read at once, and `false` when it loses either.
 */
export function watchPageActivity(
	report: (isActive: boolean) => void,
	page: EventTarget & { hidden: boolean },
	view: EventTarget
): () => void {
	const listeners = new AbortController();
	const { signal } = listeners;
	page.addEventListener('visibilitychange', () => report(!page.hidden), {
		signal,
	});
	view.addEventListener('focus', () => report(true), { signal });
	view.addEventListener('blur', () => report(false), { signal });
	return () => listeners.abort();
}
