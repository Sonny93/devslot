import { describe, expect, it } from 'vitest';

import type { Selection } from '#instances/instances.ts';
import type { Instance, Listing, Snapshot } from '#instances/types.ts';
import { groupsOf } from '#projects/groups.ts';
import {
	isFoldedProject,
	listedProjects,
	matchesProject,
	otherRepositories,
	projectsOf,
	worktreeCountOf,
} from '#projects/inventory.ts';
import type { Checkout, CheckoutKind, Project } from '#projects/types.ts';

const READ_AT = '2026-12-22T12:00:00Z';
const EVERYTHING: Selection = {
	filterId: 'all',
	sessionFilterId: 'all',
	query: '',
	project: null,
};

function instance(name: string, overrides: Partial<Instance> = {}): Instance {
	return {
		name,
		project: 'app',
		path: `/dev/.worktrees/app/${name}`,
		worktree: true,
		branch: `feat/${name}`,
		sessions: [],
		other_listeners: [],
		ports: [],
		last_activity: null,
		app: { state: 'stopped', since: null },
		description: null,
		ticket: null,
		app_url: null,
		...overrides,
	};
}

function checkout(
	kind: CheckoutKind,
	path: string,
	instanceName: string | null = null
): Checkout {
	return {
		id: path,
		kind,
		path,
		branch: null,
		instance: instanceName,
	};
}

function project(name: string, overrides: Partial<Project> = {}): Project {
	return {
		name,
		path: `/dev/${name}`,
		state: 'ready',
		is_ambiguous: false,
		last_landing: null,
		checkouts: [],
		...overrides,
	};
}

const APP = project('app', {
	checkouts: [
		checkout('leftover', '/dev/.worktrees/app/old'),
		checkout('worktree', '/dev/.worktrees/app/login', 'login'),
		checkout('clone', '/dev/.lots/one/app'),
		checkout('worktree', '/dev/.worktrees/app/try'),
	],
});
const LISTING: Listing = {
	instances: [instance('login')],
	projects: [APP, project('notes', { state: null }), project('infra')],
};
const SNAPSHOT: Snapshot = {
	ui_version: 1,
	machine: 'bmax',
	read_at: READ_AT,
	listing: LISTING,
};

describe('projectsOf', () => {
	it('should group the instances by project name when ds lists no project', () => {
		const projects = projectsOf({
			instances: [instance('login'), instance('search')],
		});

		expect(projects).toMatchObject([
			{
				name: 'app',
				path: 'app',
				state: null,
				checkouts: [{ instance: 'login' }, { instance: 'search' }],
			},
		]);
	});

	it('should keep an instance no listed project holds in a group of its own', () => {
		const projects = projectsOf({
			instances: [instance('login'), instance('stray', { project: 'tool' })],
			projects: [APP],
		});

		expect(projects.map((each) => each.name)).toEqual(['app', 'tool']);
	});

	it('should name only the repositories without a state or a folder', () => {
		const projects = projectsOf(LISTING);

		expect(listedProjects(projects).map((each) => each.name)).toEqual([
			'app',
			'infra',
		]);
		expect(otherRepositories(projects).map((each) => each.name)).toEqual([
			'notes',
		]);
	});

	it('should count the registered and unregistered worktrees alone', () => {
		expect(worktreeCountOf(projectsOf(LISTING))).toBe(2);
	});
});

describe('matchesProject', () => {
	it.each(['app', 'login', 'lots/one'])(
		'should find a project by %s',
		(query) => {
			expect(matchesProject(LISTING, APP, query)).toBe(true);
		}
	);

	it('should not find a project by a text none of its folders holds', () => {
		expect(matchesProject(LISTING, APP, 'blog')).toBe(false);
	});
});

describe('groupsOf', () => {
	it('should count the folders without instance on the page of all projects', () => {
		const [group] = groupsOf(SNAPSHOT, EVERYTHING);

		expect(group?.instances.map((each) => each.name)).toEqual(['login']);
		expect(group?.rows).toEqual([]);
		expect(group?.others.map((each) => each.kind)).toEqual([
			'worktree',
			'clone',
			'leftover',
		]);
	});

	it('should list the folders, worktrees first, on the page of a project', () => {
		const [group] = groupsOf(SNAPSHOT, {
			...EVERYTHING,
			project: '/dev/app',
		});

		expect(group?.rows.map((each) => each.kind)).toEqual([
			'worktree',
			'clone',
			'leftover',
		]);
		expect(group?.others).toEqual([]);
	});

	it('should hide the folders when a filter is set', () => {
		const groups = groupsOf(SNAPSHOT, {
			...EVERYTHING,
			filterId: 'running',
		});

		expect(groups).toEqual([]);
	});

	it('should keep only the folder the search finds on the page of a project', () => {
		const [group] = groupsOf(SNAPSHOT, {
			...EVERYTHING,
			project: '/dev/app',
			query: 'lots/one',
		});

		expect(group?.instances).toEqual([]);
		expect(group?.rows.map((each) => each.kind)).toEqual(['clone']);
	});

	it('should show the folders of a project without instance despite a filter', () => {
		const bare = project('api', {
			checkouts: [checkout('worktree', '/dev/.worktrees/api/vat')],
		});
		const snapshot = { ...SNAPSHOT, listing: { projects: [bare] } };

		const [group] = groupsOf(snapshot, {
			...EVERYTHING,
			filterId: 'running',
			project: '/dev/api',
		});

		expect(group?.rows).toHaveLength(1);
	});
});

describe('isFoldedProject', () => {
	const clone = checkout('clone', '/dev/.lots/one/infra');

	it.each([
		['to configure without any folder', 'to_configure', [], true],
		['to configure with a clone', 'to_configure', [clone], false],
		['ready without any folder', 'ready', [], false],
		['without state', null, [], false],
	] as const)(
		'should tell whether a project %s is folded',
		(_case, state, checkouts, isFolded) => {
			const infra = project('infra', { state, checkouts: [...checkouts] });

			expect(isFoldedProject(infra)).toBe(isFolded);
		}
	);
});
