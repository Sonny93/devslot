/**
 * The server of the mockup, inside the page: the exports of `#api.ts`, answered
 * from a fixture that a removal changes until the page is reloaded.
 */

import type * as api from '#api.ts';
import { instancesOf } from '#instances/instances.ts';
import fixture from '#ui/visual/fixtures/inventaire.json' with { type: 'json' };
import {
	type InventoryListing,
	folderNameOf,
} from '#ui/visual/mockup/inventory.ts';

export type Answer = api.Answer;

const LATENCY_MS = 250;
const PREVIEW_DIGEST = '9f2c4a1b7e3d0c55';
const LOG_LINES = [
	'10:31:58 [info] starting HTTP server',
	'10:32:01 [warn] deprecated option "cors.origin" will be removed in a later version',
	'10:32:04 [info] server is listening',
];

let listing = structuredClone(fixture.listing) as InventoryListing;

async function answer(result?: unknown): Promise<Answer> {
	await new Promise((resolve) => setTimeout(resolve, LATENCY_MS));
	return { status: 200, body: { ok: true, result } };
}

/** An instance goes by its name, a folder without instance by its own. */
function checkoutNamed(name: string) {
	return listing.projects
		.flatMap((project) => project.checkouts)
		.find(
			(checkout) =>
				checkout.instance === name ||
				checkout.id === name ||
				(checkout.instance === null && folderNameOf(checkout.path) === name)
		);
}

function forget(name: string) {
	const removed = checkoutNamed(name);
	listing = {
		...listing,
		instances: instancesOf(listing).filter(
			(instance) => instance.name !== name
		),
		projects: listing.projects.map((project) => ({
			...project,
			checkouts: project.checkouts.filter(
				(checkout) => checkout.id !== removed?.id
			),
		})),
	};
}

export const fetchState: typeof api.fetchState = () =>
	answer({ ui_version: 1, ...fixture, listing });

export const postAction: typeof api.postAction = () => answer();

export const fetchLogs: typeof api.fetchLogs = () =>
	answer({ lines: LOG_LINES });

export const fetchRemovalPreview: typeof api.fetchRemovalPreview = (name) => {
	const checkout = checkoutNamed(name);
	return answer({
		path: checkout?.path,
		branch: { name: checkout?.branch, will_be_deleted: false },
		removable: true,
		blockers: [],
		digest: PREVIEW_DIGEST,
		will_stop: [],
		left_running: [],
		deletes_ignored_files: true,
		kept: null,
	});
};

export const postRemoval: typeof api.postRemoval = (name) => {
	forget(name);
	return answer({ outcome: 'removed', branch: 'kept' });
};
