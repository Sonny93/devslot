/** The selection and the page live in the URL fragment, never in a request. */

export const SERVICES_HASH = '#services';

export type PageName = 'instances' | 'services';

export function pageFromHash(hash: string): PageName {
	return hash === SERVICES_HASH ? 'services' : 'instances';
}

export function selectionFromHash(hash: string): string | null {
	const name = /^#instance=([^&]+)$/.exec(hash)?.[1];
	if (name === undefined) {
		return null;
	}
	try {
		return decodeURIComponent(name);
	} catch {
		return null;
	}
}

export function hashForSelection(name: string): string {
	return `#instance=${encodeURIComponent(name)}`;
}
