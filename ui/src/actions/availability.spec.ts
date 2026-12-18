import { describe, expect, it } from 'vitest';

import {
	blockedByOf,
	canRun,
	hasOwnServices,
	openTargetOf,
	primaryActionOf,
} from '#actions/availability.ts';
import { buildInstance } from '#instances/instance_factory.ts';
import type { Instance } from '#instances/types.ts';

const FOREIGN_LISTENER = [{ port: 20100, pid: 42, comm: 'node' }];
const OWN_SERVICE = [{ name: 'db', running: false }];

function withState(state: string, overrides: Partial<Instance> = {}) {
	return buildInstance({ app: { state, since: null }, ...overrides });
}

describe('openTargetOf', () => {
	it('should open through the Tunneler link when the instance has one', () => {
		const tunneler = { url: 'tunneler://ds/vega/3f2a', command: null };

		expect(openTargetOf(buildInstance({ tunneler }))).toEqual({
			href: 'tunneler://ds/vega/3f2a',
			isTunneler: true,
		});
	});

	it('should never open a Tunneler link of another scheme', () => {
		// oxlint-disable-next-line no-script-url -- the refused input under test
		const tunneler = { url: 'javascript:alert(1)', command: null };

		expect(openTargetOf(buildInstance({ tunneler }))?.isTunneler).toBe(false);
	});

	it('should never link an address outside localhost', () => {
		const instance = buildInstance({ app_url: 'http://evil.example:80' });

		expect(openTargetOf(instance)).toBeNull();
	});
});

describe('primaryActionOf', () => {
	it.each([
		['running', 'open', 'Ouvrir'],
		['starting', 'waiting', 'Démarrage…'],
		['stopped', 'action', 'Démarrer'],
		['failed', 'action', 'Redémarrer'],
	])('should offer for a %s app a button of kind %s', (state, kind, label) => {
		expect(primaryActionOf(withState(state))).toMatchObject({ kind, label });
	});

	it('should offer no Ouvrir without an address', () => {
		const instance = withState('running', { app_url: null });

		expect(primaryActionOf(instance).kind).toBe('none');
	});

	it('should offer only Ouvrir for an app started outside devslot', () => {
		const foreign = withState('stopped', {
			other_listeners: FOREIGN_LISTENER,
		});

		expect(primaryActionOf(foreign).kind).toBe('open');
	});

	it('should offer to start the own services of an instance without app', () => {
		const instance = buildInstance({ app: undefined, services: OWN_SERVICE });

		expect(primaryActionOf(instance)).toEqual({
			kind: 'action',
			id: 'start',
			label: 'Démarrer les services',
		});
	});

	it.each<[string, Partial<Instance>]>([
		['there is neither app nor service', { app: undefined, services: [] }],
		['systemd did not answer', { app: null }],
	])('should offer nothing when %s', (_case, overrides) => {
		expect(primaryActionOf(buildInstance(overrides)).kind).toBe('none');
	});
});

describe('the start of an instance without app', () => {
	it.each([
		['stopped', false, [{ name: 'db', running: false }], true],
		['running', true, [{ name: 'db', running: true }], false],
		['in an unknown state', null, [{ name: 'db', running: null }], true],
		['absent', false, [], false],
	])(
		'should be offered or not when its services are %s',
		(_case, servicesRunning, services, isOffered) => {
			const instance = buildInstance({
				app: undefined,
				services,
				services_running: servicesRunning,
			});

			expect(canRun(instance, 'start')).toBe(isOffered);
			expect(primaryActionOf(instance).kind).toBe(
				isOffered ? 'action' : 'none'
			);
		}
	);

	it('should keep Tout arrêter once its services run', () => {
		const instance = buildInstance({
			app: undefined,
			services: OWN_SERVICE,
			services_running: true,
		});

		expect(canRun(instance, 'stop-all')).toBe(true);
	});
});

describe('hasOwnServices', () => {
	it.each<[boolean, string, Partial<Instance>]>([
		[true, 'services are listed', { services: OWN_SERVICE }],
		[false, 'the list is empty', { services: [] }],
		[
			true,
			'a service port is not shared',
			{ ports: [{ var: 'DB_PORT', port: 1, kind: 'service' }] },
		],
		[
			false,
			'the only service port is shared',
			{
				ports: [
					{
						var: 'DB_PORT',
						port: 1,
						kind: 'service',
						shared: { server: 'postgres' },
					},
				],
			},
		],
	])('should be %s when %s', (expected, _case, overrides) => {
		expect(hasOwnServices(buildInstance(overrides))).toBe(expected);
	});
});

describe('blockedByOf', () => {
	const free = { isOffline: false, isPending: false, runningActions: [] };

	it.each([
		['nothing runs', free, null],
		['an action is pending', { ...free, isPending: true }, 'busy'],
		[
			'the server lists an action of the instance',
			{
				...free,
				runningActions: [{ instance: 'a', action: 'start', since: null }],
			},
			'busy',
		],
		[
			'the server lists an action of another instance',
			{
				...free,
				runningActions: [{ instance: 'b', action: 'start', since: null }],
			},
			null,
		],
		['the interface is offline', { ...free, isOffline: true }, 'offline'],
	])('should tell why when %s', (_case, blockers, expected) => {
		expect(blockedByOf('a', blockers)).toBe(expected);
	});
});
