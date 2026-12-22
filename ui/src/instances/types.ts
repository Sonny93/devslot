/** The parts of `ds ls --json` and of `GET /api/state` the interface reads. */

import type { Project } from '#projects/types.ts';

type Port = {
	var: string;
	port: number;
	kind: 'web' | 'service';
	service?: string;
	url?: string;
	shared?: { server: string; database?: string; test_database?: string };
};

export type App = {
	state: string;
	since: string | null;
	memory_bytes?: number;
	failure?: string;
	exit_status?: number | null;
};

/** A compose service of the instance that no shared server replaces. */
export type Service = {
	name: string;
	image?: string | null;
	build?: boolean;
	running: boolean | null;
};

export type Instance = {
	name: string;
	project: string | null;
	path: string;
	folder?: 'present' | 'missing';
	worktree: boolean | null;
	branch: string | null;
	/** Absent: the instance has no app. `null`: systemd did not answer. */
	app?: App | null;
	sessions: { id: string | null; title: string | null }[];
	other_listeners: { port: number; pid: number | null; comm: string | null }[];
	ports: Port[];
	services?: Service[];
	/** Whether a compose container of the instance runs, `null` when unknown. */
	services_running?: boolean | null;
	last_activity: string | null;
	description: string | null;
	ticket: { url: string; host: string } | null;
	/** Where the app opens without Tunneler, `null` without a web port. */
	app_url: string | null;
	tunneler?: { url: string; command: string | null } | null;
};

/** An action the server is running, whichever page asked for it. */
export type RunningAction = {
	instance: string;
	action: string;
	since: string | null;
};

export type SharedServer = {
	name: string;
	image?: string;
	family?: string;
	state: string | null;
	memory_bytes: number | null;
	ports?: { port: number; target?: number; url?: string }[];
};

export type KeptWorktree = {
	instance: string | null;
	date: string;
	reason: string;
};

export type Listing = {
	ui?: { port: number };
	shared?: SharedServer[];
	kept_worktrees?: KeptWorktree[];
	instances?: Instance[];
	/** With the capability `projects`. */
	projects?: Project[];
	/** Some folders were left unread. */
	projects_partial?: boolean;
};

export type Snapshot = {
	ui_version: number;
	machine: string;
	read_at: string;
	actions?: RunningAction[];
	listing: Listing;
};
