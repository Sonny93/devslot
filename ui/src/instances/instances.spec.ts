import { describe, expect, it } from 'vitest';

import {
	appStatus,
	filterCounts,
	groupByProject,
	isInTransition,
	isInactive,
	keptNoteOf,
	matchesFilter,
	matchesSearch,
	projectLabel,
	servicesOf,
	visibleInstances,
} from '#instances/instances.ts';
import type { Selection } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';

const READ_AT = '2026-12-17T12:00:00Z';
const DAY_MS = 24 * 60 * 60 * 1000;
const HELD_WEB_PORT = [{ port: 20100, pid: 7, comm: 'vite' }];

function timeBefore(milliseconds: number) {
	return new Date(Date.parse(READ_AT) - milliseconds).toISOString();
}

function worktree(overrides: Partial<Instance> = {}): Instance {
	return {
		name: 'app-feature',
		project: 'app',
		path: '/work/app-feature',
		worktree: true,
		branch: 'feat/search',
		sessions: [],
		other_listeners: [],
		ports: [{ var: 'PORT', port: 20100, kind: 'web' }],
		last_activity: timeBefore(8 * DAY_MS),
		app: { state: 'stopped', since: null },
		description: null,
		ticket: null,
		app_url: null,
		...overrides,
	};
}

describe('isInactive', () => {
	it('should be inactive when a linked worktree has been idle for 8 days', () => {
		expect(isInactive(worktree(), READ_AT)).toBe(true);
	});

	it.each<[string, Partial<Instance>]>([
		['idle for 6 days', { last_activity: timeBefore(6 * DAY_MS) }],
		['the main checkout', { worktree: false }],
		['used by a session', { sessions: [{ id: 'a', title: null }] }],
		['of unknown activity', { last_activity: null }],
		['running its app', { app: { state: 'running', since: null } }],
		[
			'holding its web port outside devslot',
			{ other_listeners: HELD_WEB_PORT },
		],
	])('should not be inactive when %s', (_case, overrides) => {
		expect(isInactive(worktree(overrides), READ_AT)).toBe(false);
	});
});

describe('filters and search', () => {
	it.each(['running', 'starting', 'stopping'])(
		'should keep a %s app in the running filter',
		(state) => {
			const instance = worktree({ app: { state, since: null } });
			expect(matchesFilter(instance, 'running', READ_AT)).toBe(true);
		}
	);

	it('should keep an app started outside devslot in the running filter', () => {
		const instance = worktree({ other_listeners: HELD_WEB_PORT });
		expect(matchesFilter(instance, 'running', READ_AT)).toBe(true);
	});

	it.each([{ state: 'failed', since: null }, undefined])(
		'should leave the app %o out of the running filter',
		(app) => {
			expect(matchesFilter(worktree({ app }), 'running', READ_AT)).toBe(false);
		}
	);

	it.each([
		['APP', true],
		['feature', true],
		['FEAT/sea', true],
		['equipes', true],
		['écran', true],
		['nothing', false],
	])('should answer the search %s with %s', (query, isFound) => {
		const instance = worktree({ description: "Refonte de l'écran Équipes" });
		expect(matchesSearch(instance, query)).toBe(isFound);
	});

	it('should combine the project, the filter and the search', () => {
		const instances = [
			worktree(),
			worktree({ name: 'other', project: 'tool' }),
		];
		const selection = {
			filterId: 'inactive',
			sessionFilterId: 'all',
			query: '',
			project: 'tool',
		} as const;
		const names = visibleInstances(instances, selection, READ_AT).map(
			(instance) => instance.name
		);
		expect(names).toEqual(['other']);
	});

	it('should count each filter', () => {
		const running = worktree({ app: { state: 'running', since: null } });
		expect(filterCounts([worktree(), running], READ_AT)).toEqual({
			all: 2,
			running: 1,
			inactive: 1,
		});
	});

	it('should group instances by project name, those without one under a placeholder', () => {
		const instances = [
			worktree({ project: null }),
			worktree({ project: 'zed' }),
			worktree(),
		];
		const names = groupByProject(instances).map((group) => group.name);

		expect(names.map(projectLabel)).toEqual(['(sans projet)', 'app', 'zed']);
	});
});

describe('appStatus', () => {
	const statusOf = (overrides: Partial<Instance>) =>
		appStatus(worktree(overrides), READ_AT);

	it.each([
		['running', 'En marche'],
		['starting', 'Démarrage'],
		['stopping', 'Arrêt'],
		['stopped', 'Arrêtée'],
		['frozen', 'inconnu'],
	])('should name the state %s "%s"', (state, label) => {
		expect(statusOf({ app: { state, since: null } }).label).toBe(label);
	});

	it.each([
		['exit-code', 'code de sortie 3'],
		['melted', 'cause inconnu'],
	])('should give the reason of the failure %s', (failure, detail) => {
		const app = { state: 'failed', since: null, failure, exit_status: 3 };
		expect(statusOf({ app })).toMatchObject({ label: 'Échec', detail });
	});

	it('should tell an unanswered systemd from an instance without app', () => {
		expect(statusOf({ app: null }).label).toMatch(/systemd n'a pas répondu/);
		expect(statusOf({ app: undefined }).label).toBe("Pas d'app");
	});

	it('should say outside devslot when another process holds the web port', () => {
		expect(statusOf({ other_listeners: HELD_WEB_PORT })).toMatchObject({
			label: 'Hors devslot',
			detail: 'vite (pid 7)',
		});
	});

	it('should measure the duration against the read time of the server', () => {
		const app = { state: 'running', since: timeBefore(2 * 60 * 60 * 1000) };
		expect(statusOf({ app }).detail).toBe('depuis 2 h');
	});

	it('should let the pending action of the page win', () => {
		expect(appStatus(worktree(), READ_AT, 'Arrêt…').label).toBe('Arrêt…');
	});
});

describe('notes and services', () => {
	it('should note a kept worktree only for its instance', () => {
		const kept = [
			{
				instance: 'app-feature',
				date: '2026-12-10',
				reason: 'uncommitted changes',
			},
			{ instance: null, date: '2026-12-11', reason: 'locked' },
		];
		expect(keptNoteOf(worktree(), kept)).toBe(
			'Gardé par devslot le 2026-12-10 : uncommitted changes'
		);
		expect(keptNoteOf(worktree({ name: 'none' }), kept)).toBeNull();
	});

	it('should join own services and shared services of the ports', () => {
		const instance = worktree({
			services: [{ name: 'redis', running: true }],
			ports: [
				{
					var: 'DB_PORT',
					port: 5432,
					kind: 'service',
					service: 'postgres',
					shared: { server: 'devslot-postgres' },
				},
			],
		});
		const { own, shared } = servicesOf(instance);
		expect(own.map((service) => service.name)).toEqual(['redis']);
		expect(shared).toEqual([{ name: 'postgres', port: 5432 }]);
	});
});

describe('isInTransition', () => {
	it.each<[boolean, string, Partial<Instance>]>([
		[true, 'starting', { app: { state: 'starting', since: null } }],
		[true, 'stopping', { app: { state: 'stopping', since: null } }],
		[false, 'running', { app: { state: 'running', since: null } }],
		[false, 'without app', { app: undefined }],
		[
			false,
			'starting while its port is held outside devslot',
			{
				app: { state: 'starting', since: null },
				other_listeners: HELD_WEB_PORT,
			},
		],
	])('should be %s when the instance is %s', (expected, _case, overrides) => {
		expect(isInTransition(worktree(overrides))).toBe(expected);
	});
});

describe('the session filter', () => {
	const session = [{ id: 'a', title: null }];
	const running = { app: { state: 'running', since: null } };
	const instances = [
		worktree({ name: 'busy', sessions: session, ...running }),
		worktree({ name: 'left', ...running }),
		worktree({ name: 'idle' }),
		worktree({ name: 'main', worktree: false, sessions: session }),
	];

	const namesShown = (selection: Partial<Selection>) =>
		visibleInstances(
			instances,
			{
				filterId: 'all',
				sessionFilterId: 'all',
				query: '',
				project: null,
				...selection,
			},
			READ_AT
		).map((instance) => instance.name);

	it.each<[string, Partial<Selection>, string[]]>([
		['with a session', { sessionFilterId: 'with' }, ['busy', 'main']],
		['without a session', { sessionFilterId: 'without' }, ['left', 'idle']],
		[
			'running without a session',
			{ filterId: 'running', sessionFilterId: 'without' },
			['left'],
		],
		[
			'inactive without a session',
			{ filterId: 'inactive', sessionFilterId: 'without' },
			['idle'],
		],
		[
			'with a session matching the search',
			{ sessionFilterId: 'with', query: 'bus' },
			['busy'],
		],
	])('should keep the worktrees %s', (_case, selection, expected) => {
		expect(namesShown(selection)).toEqual(expected);
	});
});
