import { describe, expect, it } from 'vitest';

import { emptyListText, showsTransition } from '#instances/displayed.ts';
import { buildInstance } from '#instances/instance_factory.ts';
import type { Selection } from '#instances/instances.ts';
import type { Snapshot } from '#instances/types.ts';

const EVERYTHING: Selection = {
	filterId: 'all',
	sessionFilterId: 'all',
	query: '',
	project: null,
};

function buildSnapshot(state: string): Snapshot {
	return {
		ui_version: 1,
		machine: 'vega',
		read_at: '2026-12-17T10:00:00',
		listing: {
			instances: [buildInstance({ app: { state, since: null } })],
		},
	};
}

describe('showsTransition', () => {
	it.each<[boolean, string, string, Selection | null, string | null]>([
		[false, 'the page has no list', 'starting', null, null],
		[true, 'a row starts', 'starting', EVERYTHING, null],
		[false, 'every row is settled', 'running', EVERYTHING, null],
		[
			false,
			'the starting row is filtered out',
			'starting',
			{ ...EVERYTHING, query: 'nothing' },
			null,
		],
		[
			true,
			'the panel shows a filtered out instance that stops',
			'stopping',
			{ ...EVERYTHING, query: 'nothing' },
			'app-feature',
		],
	])('should be %s when %s', (expected, _case, state, selection, name) => {
		expect(showsTransition(buildSnapshot(state), selection, name)).toBe(
			expected
		);
	});
});

describe('emptyListText', () => {
	it.each<[string, number, Selection]>([
		['Aucune instance sur cette machine.', 0, EVERYTHING],
		[
			'Aucun worktree inactif : rien à nettoyer ici.',
			2,
			{ ...EVERYTHING, filterId: 'inactive' },
		],
		['Aucun worktree ne correspond.', 2, { ...EVERYTHING, query: 'x' }],
	])('should say %j', (text, count, selection) => {
		expect(emptyListText(count, selection)).toBe(text);
	});
});
