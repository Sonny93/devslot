/** The header and the sidebar stay: only the columns under them scroll. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { fetchState } from '#api.ts';
import {
	find,
	FIXTURE_INSTANCES,
	mountApp,
	resetApi,
	stateAnswer,
	unmountApp,
} from '#ui/visual/app_harness.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const WORKTREE_COUNT = 40;
const PROJECT_COUNT = 30;

/** Forty worktrees over thirty projects, taller than any screen. */
function answerALongList() {
	const template = FIXTURE_INSTANCES[0];
	const instances = Array.from({ length: WORKTREE_COUNT }, (_, index) => ({
		...template,
		name: `project-${index % PROJECT_COUNT}-${index}`,
		project: `project-${index % PROJECT_COUNT}`,
		path: `/home/sonny/dev/project-${index}`,
	}));
	vi.mocked(fetchState).mockResolvedValue(stateAnswer(instances));
}

const topOf = (selector: string) => find(selector).getBoundingClientRect().top;

function scrollToBottom(selector: string) {
	const element = find(selector);
	element.scrollTo(0, element.scrollHeight);
	return element;
}

async function mountLongList(width: number, height: number, hash = '') {
	answerALongList();
	await mountApp(width, hash);
	await page.viewport(width, height);
}

beforeEach(() => {
	resetApi();
});

afterEach(() => {
	unmountApp();
});

describe('a list longer than the screen', () => {
	it.each([
		[1440, 900],
		[1024, 768],
		[375, 812],
	])('should scroll under the header at %d by %d', async (width, height) => {
		await mountLongList(width, height);
		const headerTop = topOf('[data-ms-slot="app-bar"]');

		const content = scrollToBottom('main');

		expect(content.scrollTop).toBeGreaterThan(0);
		expect(topOf('[data-ms-slot="app-bar"]')).toBe(headerTop);
		expect(document.scrollingElement?.scrollHeight).toBe(window.innerHeight);
		expect(window.scrollY).toBe(0);
	});

	it.each([
		[1440, 900],
		[1024, 768],
	])('should scroll the projects alone at %d by %d', async (width, height) => {
		await mountLongList(width, height);
		const sidebarTop = topOf('[data-ms-slot="sidebar"]');
		scrollToBottom('main');

		const projects = scrollToBottom('[data-ms-slot="sidebar-content"]');

		expect(projects.scrollTop).toBeGreaterThan(0);
		expect(topOf('[data-ms-slot="sidebar"]')).toBe(sidebarTop);
		for (const selector of ['a[href="#services"]', '.side-note']) {
			const { bottom } = find(selector).getBoundingClientRect();
			expect(bottom).toBeLessThanOrEqual(height);
		}
	});

	it('should scroll with the keyboard while nothing has the focus', async () => {
		await mountLongList(1440, 900);

		await userEvent.keyboard('{PageDown}');

		await vi.waitFor(() => expect(find('main').scrollTop).toBeGreaterThan(0));
	});

	it('should start at its top on another page', async () => {
		await mountLongList(1440, 900);
		scrollToBottom('main');

		await page.getByRole('button', { name: /^project-3 / }).click();

		await vi.waitFor(() => expect(find('main').scrollTop).toBe(0));
	});

	it('should leave the panel its own scroll beside it', async () => {
		await mountLongList(1440, 500, '#instance=project-0-0');
		const panelTop = topOf('aside');

		scrollToBottom('main');
		const panel = scrollToBottom('[data-ms-slot="side-panel-content"]');

		expect(panel.scrollTop).toBeGreaterThan(0);
		expect(topOf('aside')).toBe(panelTop);
		expect(find('aside').getBoundingClientRect().bottom).toBe(500);
		expect(document.scrollingElement?.scrollHeight).toBe(window.innerHeight);
	});
});
