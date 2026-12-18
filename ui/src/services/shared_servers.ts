/**
 * The shared servers of the machine, each with the instances whose ports name
 * it. No React here.
 */

import { UNKNOWN_TEXT, formatMemory, safeLink } from '#format.ts';
import { type AppStatus, instancesOf } from '#instances/instances.ts';
import type { Instance, Listing, SharedServer } from '#instances/types.ts';

const SMTP_TARGET = 1025;
const MAILBOX_UI_TARGET = 8025;
const COMMON_MAILBOX_TEXT = 'commune';
const TUNNEL_NOTE =
	"À distance, l'adresse répond quand le tunnel d'une instance qui l'utilise est ouvert.";
const UNKNOWN_STATE: ServerState = { kind: 'unknown', text: 'État inconnu' };

type ServerState = { kind: AppStatus['kind']; text: string };

const STATES: Record<string, ServerState> = {
	running: { kind: 'running', text: 'En marche' },
	stopped: { kind: 'stopped', text: 'Arrêté' },
	missing: { kind: 'failed', text: 'Conteneur introuvable' },
};

type Family = { usersColumn: string; footnote: string };

const FAMILIES: Record<string, Family> = {
	postgres: {
		usersColumn: 'Base',
		footnote:
			'Chaque instance a sa base et son rôle. La base part avec le worktree.',
	},
	mailpit: {
		usersColumn: 'Boîte',
		footnote:
			"Une seule boîte pour toutes les instances : les mails de chaque app s'y retrouvent ensemble.",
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
	return [family === 'mailpit' ? COMMON_MAILBOX_TEXT : UNKNOWN_TEXT];
}

/** Said only where an address to open meets an instance reached by a tunnel. */
function footnoteOf(
	family: Family | null,
	openUrl: string | null,
	users: readonly ServerUser[]
): string | null {
	const isTunneled =
		openUrl !== null && users.some(({ instance }) => instance.tunneler);
	const notes = [family?.footnote, isTunneled ? TUNNEL_NOTE : undefined];
	return notes.filter(Boolean).join(' ') || null;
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
	return target === MAILBOX_UI_TARGET ? 'interface' : 'port';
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
	const instances = `${users.length} instance${users.length > 1 ? 's' : ''}`;
	const apps = `${running} app${running > 1 ? 's' : ''} en marche`;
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
	const state = STATES[server.state ?? ''] ?? UNKNOWN_STATE;
	const openUrl = openUrlOf(server);
	return {
		name: server.name,
		image: server.image ?? UNKNOWN_TEXT,
		state,
		memory: server.state === 'running' ? formatMemory(server.memory_bytes) : '',
		portsText: portsTextOf(server),
		openUrl,
		usersColumn: family?.usersColumn ?? 'Base',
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
