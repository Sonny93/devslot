import { t } from '@lingui/core/macro';

import type { ActionId } from '#actions/definitions.ts';
import { safeLink } from '#format.ts';
import { foreignListener, isFolderMissing } from '#instances/instances.ts';
import type { Instance, RunningAction } from '#instances/types.ts';

const ENABLING_STATES: Record<'start' | 'restart' | 'stop', string[]> = {
	start: ['stopped', 'failed'],
	restart: ['running', 'stopped', 'failed'],
	stop: ['running', 'starting', 'failed'],
};

export type OpenTarget = { href: string; isTunneler: boolean };

export type PrimaryAction =
	| { kind: 'open'; label: string; target: OpenTarget }
	| { kind: 'action'; id: ActionId; label: string }
	| { kind: 'waiting'; label: string }
	| { kind: 'none' };

type Blockers = {
	isOffline: boolean;
	isPending: boolean;
	runningActions: readonly RunningAction[] | undefined;
};

export function hasOwnServices(instance: Instance): boolean {
	if (instance.services) {
		return instance.services.length > 0;
	}
	return instance.ports.some((port) => port.kind === 'service' && !port.shared);
}

/** For an instance without app, whose start is the one of its services. */
function canStartServices(instance: Instance): boolean {
	return hasOwnServices(instance) && instance.services_running !== true;
}

export function isOutOfDevslot(instance: Instance): boolean {
	const { app } = instance;
	return (
		app != null && app.state !== 'running' && foreignListener(instance) !== null
	);
}

export function directAddressOf(instance: Instance): string | null {
	return isFolderMissing(instance) ? null : safeLink(instance.app_url, 'local');
}

/** The address "Open" goes to: the Tunneler link when the instance has one. */
export function openTargetOf(instance: Instance): OpenTarget | null {
	if (isFolderMissing(instance)) {
		return null;
	}
	const tunneler = safeLink(instance.tunneler?.url, 'tunneler');
	if (tunneler !== null) {
		return { href: tunneler, isTunneler: true };
	}
	const direct = directAddressOf(instance);
	return direct === null ? null : { href: direct, isTunneler: false };
}

function openButtonOf(instance: Instance): PrimaryAction {
	const target = openTargetOf(instance);
	return target === null
		? { kind: 'none' }
		: { kind: 'open', label: t`Open`, target };
}

/** The main button of an instance. */
export function primaryActionOf(instance: Instance): PrimaryAction {
	const { app } = instance;
	if (isFolderMissing(instance)) {
		return { kind: 'none' };
	}
	if (isOutOfDevslot(instance)) {
		return openButtonOf(instance);
	}
	if (app === undefined) {
		return canStartServices(instance)
			? { kind: 'action', id: 'start', label: t`Start the services` }
			: { kind: 'none' };
	}
	switch (app?.state ?? '') {
		case 'running':
			return openButtonOf(instance);
		case 'starting':
			return { kind: 'waiting', label: t`Starting…` };
		case 'stopped':
			return { kind: 'action', id: 'start', label: t`Start` };
		case 'failed':
			return { kind: 'action', id: 'restart', label: t`Restart` };
		default:
			return { kind: 'none' };
	}
}

/** Whether the state of the instance lets the action run, blockers aside. */
export function canRun(instance: Instance, actionId: ActionId): boolean {
	if (isFolderMissing(instance)) {
		return false;
	}
	if (actionId === 'stop-all') {
		return hasOwnServices(instance);
	}
	if (isOutOfDevslot(instance)) {
		return false;
	}
	if (instance.app === undefined) {
		return actionId === 'start' && canStartServices(instance);
	}
	return ENABLING_STATES[actionId].includes(instance.app?.state ?? '');
}

/** Why the actions of an instance are off, `null` when they are not. */
export function blockedByOf(
	name: string,
	{ isOffline, isPending, runningActions }: Readonly<Blockers>
): 'busy' | 'offline' | null {
	if (isOffline) {
		return 'offline';
	}
	const isListed = (runningActions ?? []).some(
		(running) => running.instance === name
	);
	return isPending || isListed ? 'busy' : null;
}
