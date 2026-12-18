/**
 * The shared servers of the machine, each with the instances whose ports name
 * it. No React here.
 */

import { type MessageDescriptor, i18n } from '@lingui/core';
import { msg, plural, t } from '@lingui/core/macro';

import { formatMemory, safeLink, unknownText } from '#format.ts';
import { type AppStatus, instancesOf } from '#instances/instances.ts';
import type { Instance, Listing, SharedServer } from '#instances/types.ts';

const SMTP_TARGET = 1025;
const MAILBOX_UI_TARGET = 8025;
const TUNNEL_NOTE = msg`From another machine, the address answers when the tunnel of an instance that uses it is open.`;
const UNKNOWN_STATE: ServerStateEntry = {
	kind: 'unknown',
	text: msg`Unknown state`,
};

type ServerState = { kind: AppStatus['kind']; text: string };

type ServerStateEntry = { kind: AppStatus['kind']; text: MessageDescriptor };

const STATES: Record<string, ServerStateEntry> = {
	running: { kind: 'running', text: msg`Running` },
	stopped: {
		kind: 'stopped',
		text: msg({ message: 'Stopped', context: 'server' }),
	},
	missing: { kind: 'failed', text: msg`Container not found` },
};

type Family = {
	usersColumn: MessageDescriptor;
	footnote: MessageDescriptor;
};

const FAMILIES: Record<string, Family> = {
	postgres: {
		usersColumn: msg`Database`,
		footnote: msg`Each instance has its database and its role. The database goes with the worktree.`,
	},
	mailpit: {
		usersColumn: msg`Mailbox`,
		footnote: msg`One mailbox for all the instances: the mails of each app end up together.`,
	},
};

export type ServerUser = { instance: Instance; details: string[] };

export type SharedServerView = {
	name: string;
	image: string;
	state: ServerState;
	memory: string;
	portsText: string;
	/** The web interface of the server, `null` without one on this machine. */
	openUrl: string | null;
	usersColumn: string;
	footnote: string | null;
	users: ServerUser[];
	usageText: string;
};

function detailsOf(
	{ database, test_database }: NonNullable<Instance['ports'][number]['shared']>,
	family: string | undefined
): string[] {
	const databases = [database, test_database].filter(
		(name) => typeof name === 'string'
	);
	if (databases.length > 0) return databases;
	return [family === 'mailpit' ? t`common` : unknownText()];
}

/** Said only where an address to open meets an instance reached by a tunnel. */
function footnoteOf(
	family: Family | null,
	openUrl: string | null,
	users: readonly ServerUser[]
): string | null {
	const isTunneled =
		openUrl !== null && users.some(({ instance }) => instance.tunneler);
	const notes = [family?.footnote, isTunneled ? TUNNEL_NOTE : undefined]
		.filter((note) => note !== undefined)
		.map((note) => i18n._(note));
	return notes.join(' ') || null;
}

/** The name of the server is never split: it is only compared. */
function userOf(
	instance: Instance,
	{ name, family }: SharedServer
): ServerUser | null {
	const details = instance.ports.flatMap(({ shared }) =>
		shared?.server === name ? detailsOf(shared, family) : []
	);
	return details.length > 0
		? { instance, details: [...new Set(details)] }
		: null;
}

function portLabel(target: number | undefined): string {
	if (target === SMTP_TARGET) return 'SMTP';
	return target === MAILBOX_UI_TARGET
		? t`interface`
		: t({ message: 'port', context: 'label' });
}

function portsTextOf({ ports = [] }: SharedServer): string {
	return ports
		.map(({ port, target }) => `${portLabel(target)} ${port}`)
		.join(', ');
}

function openUrlOf({ ports = [] }: SharedServer): string | null {
	const links = ports.map(({ url }) => safeLink(url, 'local'));
	return links.find((link) => link !== null) ?? null;
}

function usageTextOf(users: readonly ServerUser[]): string {
	const running = users.filter(
		({ instance }) => instance.app?.state === 'running'
	).length;
	const instances = plural(users.length, {
		one: '# instance',
		other: '# instances',
	});
	const apps = plural(running, {
		one: '# app running',
		other: '# apps running',
	});
	return `${instances}, ${apps}`;
}

function familyOf(family: string | undefined): Family | null {
	return family !== undefined && Object.hasOwn(FAMILIES, family)
		? FAMILIES[family]
		: null;
}

function viewOf(
	server: SharedServer,
	instances: readonly Instance[]
): SharedServerView {
	const users = instances
		.map((instance) => userOf(instance, server))
		.filter((user) => user !== null);
	const family = familyOf(server.family);
	const { kind, text } = STATES[server.state ?? ''] ?? UNKNOWN_STATE;
	const openUrl = openUrlOf(server);
	return {
		name: server.name,
		image: server.image ?? unknownText(),
		state: { kind, text: i18n._(text) },
		memory: server.state === 'running' ? formatMemory(server.memory_bytes) : '',
		portsText: portsTextOf(server),
		openUrl,
		usersColumn: i18n._(family?.usersColumn ?? msg`Database`),
		footnote: footnoteOf(family, openUrl, users),
		users,
		usageText: usageTextOf(users),
	};
}

export function sharedServersOf(
	listing: Listing | undefined
): SharedServerView[] {
	const instances = instancesOf(listing);
	return (listing?.shared ?? []).map((server) => viewOf(server, instances));
}
