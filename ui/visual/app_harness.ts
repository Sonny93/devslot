/**
 * Mounts the whole interface in the browser. The spec file mocks `#api.ts`
 * with `vi.mock('#api.ts', () => apiMock())`.
 */

import '#theme/styles.ts';

import { t } from '@lingui/core/macro';
import { toast } from '@minimalstuff/ui';
import { createElement } from 'react';
import { type Root as ReactRoot, createRoot } from 'react-dom/client';
import { vi } from 'vitest';
import { page } from 'vitest/browser';

import {
	type Answer,
	fetchLogs,
	fetchRemovalPreview,
	fetchState,
	postAction,
	postRemoval,
} from '#api.ts';
import { LANGUAGE_STORAGE_KEY, followLanguage } from '#i18n/follow_language.ts';
import { Root } from '#root.tsx';
import { createQueryClient } from '#state/query_client.ts';
import { activatePseudo } from '#ui/visual/pseudo.ts';
import fixture from './fixtures/maquette.json' with { type: 'json' };

const VIEWPORT_HEIGHT = 900;

export function stateAnswer(
	instances: readonly object[] = fixture.listing.instances
): Answer {
	const listing = { ...fixture.listing, instances };
	return {
		status: 200,
		body: { ok: true, result: { ui_version: 1, ...fixture, listing } },
	};
}

export const FIXTURE_INSTANCES = fixture.listing.instances;
export const LOST_ANSWER: Answer = { status: 0, body: null };
export const DONE_ANSWER: Answer = { status: 200, body: { ok: true } };
export const FAILED_ANSWER: Answer = {
	status: 500,
	body: {
		ok: false,
		error: 'app_failed',
		output: 'pnpm dev\nError: port 20200 is already in use\n',
	},
};
export const JOURNAL_LINES = [
	'10:31:58 [info] starting HTTP server on port 20200',
	'10:32:01 [warn] deprecated option "cors.origin" will be removed in a later version',
	'10:32:04 [error] Missing environment variable APP_KEY',
	'10:32:04 <script>alert(1)</script>',
];
const JOURNAL_ANSWER: Answer = {
	status: 200,
	body: { ok: true, result: { lines: JOURNAL_LINES } },
};

function previewAnswer(overrides: object = {}): Answer {
	const preview = {
		path: '/home/sonny/dev/.worktrees/my-links/old-ui',
		branch: { name: 'chore/old-ui-cleanup', will_be_deleted: true },
		removable: true,
		blockers: [],
		digest: '9f2c4a1b7e3d0c55',
		will_stop: [],
		left_running: [],
		deletes_ignored_files: true,
		kept: null,
		...overrides,
	};
	return { status: 200, body: { ok: true, result: preview } };
}

export const REFUSED_PREVIEW = previewAnswer({
	removable: false,
	blockers: [{ code: 'unreachable_commits', count: 2 }],
});

export const REMOVED_ANSWER: Answer = {
	status: 200,
	body: { ok: true, result: { outcome: 'removed', branch: 'deleted' } },
};

export function resetApi() {
	vi.mocked(fetchState).mockReset().mockResolvedValue(stateAnswer());
	vi.mocked(fetchLogs).mockReset().mockResolvedValue(JOURNAL_ANSWER);
	vi.mocked(postAction).mockReset().mockResolvedValue(DONE_ANSWER);
	vi.mocked(fetchRemovalPreview).mockReset().mockResolvedValue(previewAnswer());
	vi.mocked(postRemoval).mockReset().mockResolvedValue(REMOVED_ANSWER);
}

let reactRoot: ReactRoot | undefined;
let stopFollowing: (() => void) | undefined;

/**
 * `system` follows the browser, `stored` keeps what a previous page chose and
 * `pseudo` shows what no catalog holds.
 */
export type MountLanguage = 'fr' | 'en' | 'system' | 'stored' | 'pseudo';

function speak(language: MountLanguage) {
	if (language !== 'stored') {
		const choice = language === 'pseudo' ? 'en' : language;
		localStorage.setItem(LANGUAGE_STORAGE_KEY, choice);
	}
	stopFollowing = followLanguage();
	if (language === 'pseudo') activatePseudo();
}

/** Fades and slides of the library, which would be measured half way. */
export async function animationsEnd() {
	await Promise.all(
		document
			.getAnimations()
			.filter((animation) => animation.effect?.getTiming().iterations === 1)
			.map((animation) => animation.finished.catch(() => null))
	);
}

export function find(selector: string): HTMLElement {
	const element = document.querySelector<HTMLElement>(selector);
	if (!element) {
		throw new Error(`nothing matches ${selector}`);
	}
	return element;
}

export async function mountApp(
	width: number,
	hash = '',
	language: MountLanguage = 'fr'
) {
	await page.viewport(width, VIEWPORT_HEIGHT);
	speak(language);
	window.location.hash = hash;
	const container = document.createElement('div');
	document.body.append(container);
	reactRoot = createRoot(container);
	reactRoot.render(createElement(Root, { client: createQueryClient() }));
	await vi.waitUntil(() => document.querySelector('.freshness.tone-ok'));
	if (hash.startsWith('#instance=')) {
		// The panel slides in from outside the viewport.
		await vi.waitUntil(
			() => find('aside').getBoundingClientRect().right <= width
		);
	}
	await animationsEnd();
}

/** The store of the toasts outlives the interface. */
function closeApp() {
	toast.dismiss();
	reactRoot?.unmount();
	stopFollowing?.();
	document.body.replaceChildren();
}

export async function reloadApp(width: number) {
	closeApp();
	await mountApp(width, window.location.hash, 'stored');
}

export function unmountApp() {
	closeApp();
	localStorage.removeItem(LANGUAGE_STORAGE_KEY);
}

export const menuButtonOf = (name: string) =>
	page.getByRole('button', { name: t`Other actions for ${name}` });

export const menuItem = (name: string | RegExp) =>
	page.getByRole('menuitem', { name });
