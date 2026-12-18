import { plural, t } from '@lingui/core/macro';

import {
	directAddressOf,
	hasOwnServices,
	openTargetOf,
} from '#actions/availability.ts';
import {
	elapsedMilliseconds,
	formatDuration,
	formatShortClock,
	unknownText,
} from '#format.ts';
import {
	type AppStatus,
	appStatus,
	foreignListener,
	keptNoteOf,
} from '#instances/instances.ts';
import type { Instance, KeptWorktree } from '#instances/types.ts';

export type Note = { tone: 'bad' | 'warn' | 'kept'; text: string };

/**
 * The state in one line: the word and how long. The cause of a failure and the
 * process that holds a port are said apart.
 */
export function statusLineOf(
	instance: Instance,
	readAt: string,
	pendingLabel: string | null
): { kind: AppStatus['kind']; text: string } {
	const { kind, label, detail } = appStatus(instance, readAt, pendingLabel);
	if (kind === 'foreign') {
		return { kind, text: label };
	}
	if (kind !== 'failed') {
		return { kind, text: `${label} ${detail}`.trim() };
	}
	const since = elapsedMilliseconds(instance.app?.since, readAt);
	const duration = formatDuration(since);
	return { kind, text: duration ? t`${label} for ${duration}` : label };
}

function servicesStateOf(instance: Instance): string {
	const { services_running: isRunning } = instance;
	if (isRunning === true) return t`services running`;
	return isRunning === false
		? t`services stopped`
		: t`services in an unknown state`;
}

/**
 * The state line of a row. Without an app it also tells the services of the
 * instance, which the panel says apart.
 */
export function rowStatusLineOf(
	instance: Instance,
	readAt: string,
	pendingLabel: string | null
): { kind: AppStatus['kind']; text: string } {
	const status = statusLineOf(instance, readAt, pendingLabel);
	if (status.kind !== 'none' || !hasOwnServices(instance)) {
		return status;
	}
	return { ...status, text: `${status.text}, ${servicesStateOf(instance)}` };
}

function failureNoteOf(instance: Instance, readAt: string): Note | null {
	const { kind, detail } = appStatus(instance, readAt);
	if (kind !== 'failed') {
		return null;
	}
	const cause = detail.charAt(0).toUpperCase() + detail.slice(1);
	const since = Date.parse(instance.app?.since ?? '');
	if (Number.isNaN(since)) {
		return { tone: 'bad', text: `${cause}.` };
	}
	const clock = formatShortClock(since);
	return { tone: 'bad', text: t`${cause} at ${clock}.` };
}

function foreignNoteOf(instance: Instance, readAt: string): Note | null {
	const listener = foreignListener(instance);
	if (listener === null || appStatus(instance, readAt).kind !== 'foreign') {
		return null;
	}
	const holder = `${listener.comm ?? unknownText()} (pid ${listener.pid ?? unknownText()})`;
	const canOpen =
		(openTargetOf(instance) ?? directAddressOf(instance)) !== null;
	const { port } = listener;
	return {
		tone: 'warn',
		text: canOpen
			? t`Port ${port} is held by ${holder}, started outside devslot. Open works; stopping or restarting it is done from its session.`
			: t`Port ${port} is held by ${holder}, started outside devslot. Stopping or restarting it is done from its session.`,
	};
}

/** What is shown in the inset under a row. */
export function notesOf(
	instance: Instance,
	readAt: string,
	keptWorktrees: readonly KeptWorktree[] | undefined
): Note[] {
	const kept = keptNoteOf(instance, keptWorktrees);
	return [
		failureNoteOf(instance, readAt),
		foreignNoteOf(instance, readAt),
		kept === null ? null : ({ tone: 'kept', text: kept } as const),
	].filter((note) => note !== null);
}

export function sessionTextOf(sessions: Instance['sessions']): string {
	if (sessions.length === 0) {
		return t`no session`;
	}
	const titles = sessions
		.map((session) => {
			const title = session.title ?? session.id ?? unknownText();
			return t`“${title}”`;
		})
		.join(', ');
	const count = sessions.length;
	return plural(count, {
		one: `session ${titles}`,
		other: `sessions ${titles}`,
	});
}
