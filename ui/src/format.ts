import { i18n } from '@lingui/core';
import { t } from '@lingui/core/macro';

const MINUTE_MS = 60 * 1000;
const HOUR_MS = 60 * MINUTE_MS;
const DAY_MS = 24 * HOUR_MS;
const MEBIBYTE = 1024 * 1024;
const GIBIBYTE = 1024 * MEBIBYTE;
const COMBINING_MARKS = /[\u0300-\u036F]/g;
const LOCAL_LABEL_PATTERN = /^[a-z0-9-]{1,63}\.localhost$/;
const ONE_DECIMAL: Intl.NumberFormatOptions = {
	minimumFractionDigits: 1,
	maximumFractionDigits: 1,
	useGrouping: false,
};

export function unknownText(): string {
	return t`unknown`;
}

export type LinkKind = 'ticket' | 'local' | 'tunneler';

export function foldText(text: string | null | undefined): string {
	return String(text ?? '')
		.normalize('NFD')
		.replace(COMBINING_MARKS, '')
		.toLowerCase();
}

function parseTime(text: string | null | undefined): number | null {
	if (typeof text !== 'string') {
		return null;
	}
	const milliseconds = Date.parse(text);
	return Number.isNaN(milliseconds) ? null : milliseconds;
}

/** Measured against the read time of the server, never the browser clock. */
export function elapsedMilliseconds(
	sinceText: string | null | undefined,
	readAtText: string | null | undefined
): number | null {
	const since = parseTime(sinceText);
	const readAt = parseTime(readAtText);
	if (since === null || readAt === null) {
		return null;
	}
	return Math.max(0, readAt - since);
}

export function formatDuration(milliseconds: number | null): string {
	if (milliseconds === null) {
		return '';
	}
	if (milliseconds < MINUTE_MS) {
		return t`less than a minute`;
	}
	if (milliseconds < HOUR_MS) {
		const minutes = Math.floor(milliseconds / MINUTE_MS);
		return t`${minutes} min`;
	}
	if (milliseconds < DAY_MS) {
		const hours = Math.floor(milliseconds / HOUR_MS);
		return t`${hours} h`;
	}
	const days = Math.floor(milliseconds / DAY_MS);
	return t`${days} d`;
}

export function formatMemory(bytes: number | null | undefined): string {
	if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes < 0) {
		return '';
	}
	if (bytes >= GIBIBYTE) {
		const gigabytes = new Intl.NumberFormat(i18n.locale, ONE_DECIMAL).format(
			bytes / GIBIBYTE
		);
		return t`${gigabytes} GB`;
	}
	const megabytes = Math.round(bytes / MEBIBYTE);
	return t`${megabytes} MB`;
}

export function formatClock(text: string | null | undefined): string {
	const milliseconds = parseTime(text);
	return milliseconds === null
		? ''
		: new Date(milliseconds).toLocaleTimeString(i18n.locale);
}

export function formatShortClock(milliseconds: number): string {
	return new Date(milliseconds).toLocaleTimeString(i18n.locale, {
		hour: '2-digit',
		minute: '2-digit',
	});
}

function parseUrl(text: string | null | undefined): URL | null {
	if (typeof text !== 'string') {
		return null;
	}
	try {
		const url = new URL(text);
		return url.username === '' && url.password === '' ? url : null;
	} catch {
		return null;
	}
}

function isLocalLink(url: URL): boolean {
	const isLocalHost =
		url.hostname === 'localhost' || LOCAL_LABEL_PATTERN.test(url.hostname);
	return url.protocol === 'http:' && isLocalHost && /^\d+$/.test(url.port);
}

/** The address to link to, or `null` when the text must stay plain text. */
export function safeLink(
	text: string | null | undefined,
	kind: LinkKind
): string | null {
	const url = parseUrl(text);
	if (url === null) {
		return null;
	}
	if (kind === 'ticket') {
		return url.protocol === 'https:' ? url.href : null;
	}
	if (kind === 'local') {
		return isLocalLink(url) ? url.href : null;
	}
	return url.protocol === 'tunneler:' ? url.href : null;
}

export function ticketDomain(text: string | null | undefined): string | null {
	return parseUrl(text)?.hostname ?? null;
}
