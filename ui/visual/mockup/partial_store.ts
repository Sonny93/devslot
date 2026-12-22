/** The "partial list" switch of the mockup, as if the server had said so. */

import { useSyncExternalStore } from 'react';

const listeners = new Set<() => void>();
let isForced = Boolean(window.__PARTIAL__);

export function forcePartialList(next: boolean): void {
	isForced = next;
	for (const notify of listeners) notify();
}

function subscribe(notify: () => void) {
	listeners.add(notify);
	return () => void listeners.delete(notify);
}

export function useForcedPartialList(): boolean {
	return useSyncExternalStore(subscribe, () => isForced);
}
