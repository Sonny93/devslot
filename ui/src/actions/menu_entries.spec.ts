import { describe, expect, it } from 'vitest';

import { menuEntriesOf, stopAllDescription } from '#actions/menu_entries.ts';
import { buildInstance } from '#instances/instance_factory.ts';

const OWN_SERVICES = [
	{ name: 'db', running: true },
	{ name: 'cache', running: true },
];

function idsOf(entries: ReturnType<typeof menuEntriesOf>) {
	return entries.map((entry) => entry.id);
}

function enabledIdsOf(entries: ReturnType<typeof menuEntriesOf>) {
	return idsOf(entries.filter((entry) => entry.isEnabled));
}

describe('menuEntriesOf', () => {
	it('should list every entry of a linked worktree in order', () => {
		const instance = buildInstance({ services: OWN_SERVICES });

		expect(idsOf(menuEntriesOf(instance, true))).toEqual([
			'restart',
			'stop',
			'stop-all',
			'journal',
			'copy_path',
			'remove',
		]);
	});

	it('should offer neither Tout arrêter without own services nor removal of the main checkout', () => {
		const instance = buildInstance({ worktree: false, services: [] });

		expect(idsOf(menuEntriesOf(instance, true))).toEqual([
			'restart',
			'stop',
			'journal',
			'copy_path',
		]);
	});

	it('should offer no app entry without an app', () => {
		const instance = buildInstance({ app: undefined, worktree: false });

		expect(idsOf(menuEntriesOf(instance, true))).toEqual(['copy_path']);
	});

	it.each([
		['running', ['restart', 'stop']],
		['stopped', ['restart']],
		['failed', ['restart', 'stop']],
		['starting', ['stop']],
	])('should enable the actions that fit a %s app', (state, expected) => {
		const instance = buildInstance({
			app: { state, since: null },
			worktree: false,
		});

		const enabled = enabledIdsOf(menuEntriesOf(instance, true));

		expect(enabled).toEqual([...expected, 'journal', 'copy_path']);
	});

	it('should keep only the reading entries while the instance is not free', () => {
		const instance = buildInstance({ services: OWN_SERVICES });

		expect(enabledIdsOf(menuEntriesOf(instance, false))).toEqual([
			'journal',
			'copy_path',
		]);
	});

	it('should neither restart nor stop an app started outside devslot', () => {
		const foreign = buildInstance({
			app: { state: 'stopped', since: null },
			other_listeners: [{ port: 20100, pid: 42, comm: 'node' }],
		});

		expect(enabledIdsOf(menuEntriesOf(foreign, true))).toEqual([
			'journal',
			'copy_path',
			'remove',
		]);
	});
});

describe('stopAllDescription', () => {
	it('should name no app for an instance without one', () => {
		const instance = buildInstance({
			app: undefined,
			services: [{ name: 'redis', running: true }],
		});

		expect(stopAllDescription(instance)).toBe('Arrête les services (redis).');
	});

	it('should name the services, the processes and the sessions', () => {
		const description = stopAllDescription(
			buildInstance({
				services: OWN_SERVICES,
				other_listeners: [{ port: 20100, pid: 4242, comm: 'node' }],
				sessions: [{ id: 's1', title: 'Refonte' }],
			})
		);

		expect(description).toContain('db, cache');
		expect(description).toContain('4242 node (port 20100)');
		expect(description).toContain(
			'Les sessions ouvertes ne sont pas arrêtées : Refonte'
		);
	});
});
