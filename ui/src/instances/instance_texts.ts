import {
	directAddressOf,
	hasOwnServices,
	openTargetOf,
} from '#actions/availability.ts';
import {
	UNKNOWN_TEXT,
	elapsedMilliseconds,
	formatDuration,
	formatShortClock,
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
	return { kind, text: duration ? `${label} depuis ${duration}` : label };
}

function servicesStateOf(instance: Instance): string {
	const { services_running: isRunning } = instance;
	if (isRunning === true) return 'services en marche';
	return isRunning === false ? 'services arrêtés' : 'services à l’état inconnu';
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
	const time = Number.isNaN(since) ? '' : ` à ${formatShortClock(since)}`;
	return { tone: 'bad', text: `${cause}${time}.` };
}

function foreignNoteOf(instance: Instance, readAt: string): Note | null {
	const listener = foreignListener(instance);
	if (listener === null || appStatus(instance, readAt).kind !== 'foreign') {
		return null;
	}
	const holder = `${listener.comm ?? UNKNOWN_TEXT} (pid ${listener.pid ?? UNKNOWN_TEXT})`;
	const canOpen =
		(openTargetOf(instance) ?? directAddressOf(instance)) !== null;
	const advice = canOpen
		? "Ouvrir marche ; l'arrêter ou le redémarrer"
		: "L'arrêter ou le redémarrer";
	return {
		tone: 'warn',
		text: `Le port ${listener.port} est tenu par ${holder}, lancé hors devslot. ${advice} se fait depuis sa session.`,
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
		return 'aucune session';
	}
	const titles = sessions
		.map((session) => `« ${session.title ?? session.id ?? UNKNOWN_TEXT} »`)
		.join(', ');
	return `${sessions.length > 1 ? 'sessions' : 'session'} ${titles}`;
}
