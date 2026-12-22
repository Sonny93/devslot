import { type MessageDescriptor, i18n } from '@lingui/core';
import { msg, t } from '@lingui/core/macro';

import {
	elapsedMilliseconds,
	foldText,
	formatDuration,
	unknownText,
} from '#format.ts';
import type { App, Instance, KeptWorktree, Listing } from '#instances/types.ts';

const INACTIVITY_THRESHOLD_DAYS = 7;
const DAY_MS = 24 * 60 * 60 * 1000;
const LIVE_STATES = ['running', 'starting', 'stopping'];
/** The group of the instances without a project: a key, shown translated. */
const NO_PROJECT_KEY = '(no project)';
const FAILURE_TEXTS: Record<string, MessageDescriptor> = {
	'exit-code': msg`exit code`,
	signal: msg`killed by a signal`,
	'oom-kill': msg`out of memory`,
	timeout: msg`timed out`,
	'core-dump': msg`crash (core dump)`,
	other: msg`other cause`,
};

export const FILTERS = [
	{ id: 'all', label: msg`All` },
	{ id: 'running', label: msg`Running` },
	{ id: 'inactive', label: msg`Inactive` },
] as const;

export type FilterId = (typeof FILTERS)[number]['id'];

export const SESSION_FILTERS = [
	{ id: 'all', label: msg({ message: 'All', context: 'sessions' }) },
	{ id: 'with', label: msg({ message: 'With', context: 'sessions' }) },
	{ id: 'without', label: msg({ message: 'Without', context: 'sessions' }) },
] as const;

export type SessionFilterId = (typeof SESSION_FILTERS)[number]['id'];

export type Selection = {
	filterId: FilterId;
	sessionFilterId: SessionFilterId;
	query: string;
	/** The path of the project whose page is shown, `null` for all. */
	project: string | null;
};

export type AppStatus = {
	kind:
		| 'pending'
		| 'gone'
		| 'none'
		| 'unknown'
		| 'foreign'
		| 'running'
		| 'starting'
		| 'stopping'
		| 'stopped'
		| 'failed';
	label: string;
	detail: string;
};

export function instancesOf(listing: Listing | undefined): Instance[] {
	return Array.isArray(listing?.instances) ? listing.instances : [];
}

export function projectOf(instance: Instance): string {
	return instance.project ?? NO_PROJECT_KEY;
}

export function projectLabel(project: string): string {
	return project === NO_PROJECT_KEY ? t`(no project)` : project;
}

export function foreignListener(instance: Instance) {
	const webNumbers = instance.ports
		.filter((port) => port.kind === 'web')
		.map((port) => port.port);
	return (
		instance.other_listeners.find((listener) =>
			webNumbers.includes(listener.port)
		) ?? null
	);
}

/** devslot could tell that nothing is left at the path of the instance. */
export function isFolderMissing(instance: Instance): boolean {
	return instance.folder === 'missing';
}

function isRunning(instance: Instance): boolean {
	const isAppAlive =
		instance.app != null && LIVE_STATES.includes(instance.app.state);
	return isAppAlive || foreignListener(instance) !== null;
}

export function inactiveDays(
	instance: Instance,
	readAtText: string
): number | null {
	const idle = elapsedMilliseconds(instance.last_activity, readAtText);
	return idle === null ? null : Math.floor(idle / DAY_MS);
}

/** A linked worktree with no app, no session and no activity for a week. */
export function isInactive(instance: Instance, readAtText: string): boolean {
	const isCandidate = instance.worktree === true && !isFolderMissing(instance);
	if (!isCandidate || isRunning(instance)) {
		return false;
	}
	if (instance.sessions.length > 0) {
		return false;
	}
	const days = inactiveDays(instance, readAtText);
	return days !== null && days >= INACTIVITY_THRESHOLD_DAYS;
}

export function matchesFilter(
	instance: Instance,
	filterId: FilterId,
	readAtText: string
): boolean {
	if (filterId === 'running') {
		return isRunning(instance);
	}
	if (filterId === 'inactive') {
		return isInactive(instance, readAtText);
	}
	return true;
}

/** Only a hint: an empty list does not prove that nobody works there. */
function matchesSessionFilter(
	instance: Instance,
	sessionFilterId: SessionFilterId
): boolean {
	if (sessionFilterId === 'all') {
		return true;
	}
	const hasSession = instance.sessions.length > 0;
	return hasSession === (sessionFilterId === 'with');
}

export function matchesSearch(instance: Instance, query: string): boolean {
	const needle = foldText(query).trim();
	if (needle === '') {
		return true;
	}
	const haystack = [
		projectLabel(projectOf(instance)),
		instance.name,
		instance.branch,
		instance.description,
	];
	return haystack.some((text) => foldText(text).includes(needle));
}

export function visibleInstances(
	instances: readonly Instance[],
	{ filterId, sessionFilterId, query }: Readonly<Selection>,
	readAtText: string
): Instance[] {
	return instances.filter(
		(instance) =>
			matchesFilter(instance, filterId, readAtText) &&
			matchesSessionFilter(instance, sessionFilterId) &&
			matchesSearch(instance, query)
	);
}

export function groupByProject(instances: readonly Instance[]) {
	const groups = new Map<string, Instance[]>();
	for (const instance of instances) {
		const name = projectOf(instance);
		groups.set(name, [...(groups.get(name) ?? []), instance]);
	}
	return [...groups]
		.map(([name, members]) => ({ name, instances: members }))
		.toSorted((left, right) => left.name.localeCompare(right.name));
}

export function filterCounts(
	instances: readonly Instance[],
	readAtText: string
): Record<FilterId, number> {
	const countOf = (filterId: FilterId) =>
		instances.filter((instance) =>
			matchesFilter(instance, filterId, readAtText)
		).length;
	return {
		all: countOf('all'),
		running: countOf('running'),
		inactive: countOf('inactive'),
	};
}

function failureText(app: App): string {
	const reason = FAILURE_TEXTS[app.failure ?? ''];
	if (reason === undefined) {
		return t`unknown cause`;
	}
	return app.failure === 'exit-code' && app.exit_status != null
		? `${i18n._(reason)} ${app.exit_status}`
		: i18n._(reason);
}

function knownStatus(app: App, readAtText: string): AppStatus {
	const duration = formatDuration(elapsedMilliseconds(app.since, readAtText));
	const since = duration === '' ? '' : t`for ${duration}`;
	switch (app.state) {
		case 'running':
			return { kind: 'running', label: t`Running`, detail: since };
		case 'starting':
			return { kind: 'starting', label: t`Starting`, detail: since };
		case 'stopping':
			return { kind: 'stopping', label: t`Stopping`, detail: since };
		case 'stopped':
			return {
				kind: 'stopped',
				label: t({ message: 'Stopped', context: 'app' }),
				detail: since,
			};
		case 'failed':
			return { kind: 'failed', label: t`Failed`, detail: failureText(app) };
		default:
			return { kind: 'unknown', label: unknownText(), detail: '' };
	}
}

export function appStatus(
	instance: Instance,
	readAtText: string,
	pendingLabel: string | null = null
): AppStatus {
	if (pendingLabel !== null) {
		return { kind: 'pending', label: pendingLabel, detail: '' };
	}
	if (isFolderMissing(instance)) {
		return { kind: 'gone', label: t`Folder not found`, detail: '' };
	}
	const { app } = instance;
	if (app === undefined) {
		return { kind: 'none', label: t`No app`, detail: '' };
	}
	if (app === null) {
		return {
			kind: 'unknown',
			label: t`Unknown state (systemd did not answer)`,
			detail: '',
		};
	}
	const listener = foreignListener(instance);
	if (app.state !== 'running' && listener !== null) {
		return {
			kind: 'foreign',
			label: t`Outside devslot`,
			detail: `${listener.comm ?? unknownText()} (pid ${listener.pid ?? unknownText()})`,
		};
	}
	return knownStatus(app, readAtText);
}

export function isInTransition(instance: Instance): boolean {
	const { kind } = appStatus(instance, '');
	return kind === 'starting' || kind === 'stopping';
}

export function keptNoteOf(
	instance: Instance,
	keptWorktrees: readonly KeptWorktree[] | undefined
): string | null {
	const entry = keptWorktrees?.find((kept) => kept.instance === instance.name);
	if (!entry) {
		return null;
	}
	const { date, reason } = entry;
	return t`Kept by devslot on ${date}: ${reason}`;
}

export function servicesOf(instance: Instance) {
	const shared = instance.ports
		.filter((port) => port.shared)
		.map((port) => ({ name: port.service ?? port.var, port: port.port }));
	return { own: instance.services ?? [], shared };
}
