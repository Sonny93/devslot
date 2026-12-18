import { describe, expect, it } from 'vitest';

import { instancesOf } from '#instances/instances.ts';
import type { Instance, Listing } from '#instances/types.ts';
import {
	headingOf,
	projectEntries,
	runningServerCount,
} from '#shell/summary.ts';

const MEBIBYTE = 1024 * 1024;

function instance(project: string, state: string): Instance {
	return {
		name: `${project}-${state}`,
		project,
		path: '/work',
		worktree: true,
		branch: null,
		app: { state, since: null, memory_bytes: 100 * MEBIBYTE },
		sessions: [],
		other_listeners: [],
		ports: [],
		last_activity: null,
		description: null,
		ticket: null,
		app_url: null,
	};
}

const LISTING: Listing = {
	instances: [
		instance('web', 'failed'),
		instance('api', 'running'),
		instance('api', 'stopped'),
	],
	shared: [
		{ name: 'postgres', state: 'running', memory_bytes: 40 * MEBIBYTE },
		{ name: 'mailpit', state: 'stopped', memory_bytes: null },
	],
};

describe('summary', () => {
	it('should list the projects by name with their totals and running apps', () => {
		expect(projectEntries(LISTING.instances ?? [])).toEqual([
			{ name: 'api', total: 2, running: 1 },
			{ name: 'web', total: 1, running: 0 },
		]);
	});

	it('should count the running shared servers', () => {
		expect(runningServerCount(LISTING)).toBe(1);
	});

	it('should sum up the machine', () => {
		expect(headingOf(LISTING, 'instances', null)).toEqual({
			title: 'Tous les projets',
			crumb: 'vue d’ensemble',
			summary: '3 worktrees, 1 app en marche, 100 Mo.',
		});
	});

	it('should sum up one project', () => {
		expect(headingOf(LISTING, 'instances', 'web')).toEqual({
			title: 'web',
			crumb: 'projet',
			summary: '1 worktree, 0 app en marche, 0 Mo.',
		});
	});

	it('should sum up the shared servers on the services page', () => {
		expect(headingOf(LISTING, 'services', null).summary).toBe(
			'2 serveurs partagés pour 0 instance, 40 Mo.'
		);
	});

	it('should not invent figures before the first read', () => {
		expect(headingOf(undefined, 'instances', null).summary).toBe(
			'Pas encore de lecture.'
		);
	});
});

describe('projectEntries', () => {
	it('should keep the projects holding an instance the search matches', () => {
		const entries = projectEntries(instancesOf(LISTING), 'api-stopped');

		expect(entries).toEqual([{ name: 'api', total: 2, running: 1 }]);
	});
});
