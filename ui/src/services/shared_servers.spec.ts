import { describe, expect, it } from 'vitest';

import { buildInstance } from '#instances/instance_factory.ts';
import type { Instance, SharedServer } from '#instances/types.ts';
import { sharedServersOf } from '#services/shared_servers.ts';

const POSTGRES: SharedServer = {
	name: 'devslot-postgres-18',
	image: 'postgres:18',
	family: 'postgres',
	state: 'running',
	memory_bytes: 52_428_800,
	ports: [{ port: 20000, target: 5432 }],
};

const MAILPIT: SharedServer = {
	name: 'devslot-mailpit',
	image: 'axllent/mailpit:v1.28',
	family: 'mailpit',
	state: 'running',
	memory_bytes: 20_971_520,
	ports: [
		{ port: 20001, target: 1025 },
		{ port: 20002, target: 8025, url: 'http://localhost:20002' },
	],
};

const USER: Instance = buildInstance({
	name: 'app-auth',
	ports: [
		{
			var: 'DB_PORT',
			port: 20000,
			kind: 'service',
			shared: {
				server: POSTGRES.name,
				database: 'app_auth',
				test_database: 'app_auth_test',
			},
		},
		{
			var: 'SMTP_PORT',
			port: 20001,
			kind: 'service',
			shared: { server: MAILPIT.name },
		},
		{
			var: 'MAIL_UI_PORT',
			port: 20002,
			kind: 'service',
			shared: { server: MAILPIT.name },
		},
	],
});

function viewOf(server: SharedServer, instances: Instance[] = [USER]) {
	const [view] = sharedServersOf({ shared: [server], instances });
	if (!view) throw new Error('the server is missing');
	return view;
}

describe('sharedServersOf', () => {
	it('should join the instances that use a server by its name', () => {
		const other = buildInstance({ name: 'other' });

		const view = viewOf(POSTGRES, [USER, other]);

		expect(view.users).toEqual([
			{ instance: USER, details: ['app_auth', 'app_auth_test'] },
		]);
		expect(view.usageText).toBe('1 instance, 1 app en marche');
		expect(view.portsText).toBe('port 20000');
		expect(view.memory).toBe('50 Mo');
		expect(view.openUrl).toBeNull();
	});

	it('should show the common mailbox once and open its web interface', () => {
		const view = viewOf(MAILPIT);

		expect(view.users.map(({ details }) => details)).toEqual([['commune']]);
		expect(view.usersColumn).toBe('Boîte');
		expect(view.portsText).toBe('SMTP 20001, interface 20002');
		expect(view.openUrl).toBe('http://localhost:20002/');
	});

	it('should say how to reach the mailbox when an instance has a tunnel', () => {
		const tunneled = {
			...USER,
			tunneler: { url: 'tunneler://open?host=bmax', command: null },
		};

		expect(viewOf(MAILPIT, [tunneled]).footnote).toMatch(/À distance/);
		expect(viewOf(MAILPIT).footnote).not.toMatch(/À distance/);
		expect(viewOf(POSTGRES, [tunneled]).footnote).not.toMatch(/À distance/);
	});

	it('should keep a server nobody uses', () => {
		const view = viewOf(POSTGRES, []);

		expect(view.users).toEqual([]);
		expect(view.usageText).toBe('0 instance, 0 app en marche');
	});

	it('should not link an address outside this machine', () => {
		const server = {
			...MAILPIT,
			ports: [{ port: 1, target: 8025, url: 'https://evil.example/' }],
		};

		expect(viewOf(server).openUrl).toBeNull();
	});

	it.each([
		['stopped', 'stopped', 'Arrêté'],
		['missing', 'failed', 'Conteneur introuvable'],
		['paused', 'unknown', 'État inconnu'],
		[null, 'unknown', 'État inconnu'],
	])('should read the state %s without its memory', (state, kind, text) => {
		const view = viewOf({ ...POSTGRES, state });

		expect(view.state).toEqual({ kind, text });
		expect(view.memory).toBe('');
	});

	it('should claim nothing about a family it does not know', () => {
		const view = viewOf({ ...MAILPIT, family: 'constructor' });

		expect(view.footnote).toBeNull();
		expect(view.users.map(({ details }) => details)).toEqual([['inconnu']]);
	});

	it('should read a listing without shared servers as none', () => {
		expect(sharedServersOf({ instances: [USER] })).toEqual([]);
	});
});
