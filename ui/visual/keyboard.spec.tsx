/** Where the focus goes and what Escape takes, when the page changes. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { fetchLogs, fetchState, postAction } from '#api.ts';
import {
	FAILED_ANSWER,
	find,
	FIXTURE_INSTANCES,
	LOST_ANSWER,
	menuButtonOf,
	menuItem,
	mountApp,
	resetApi,
	stateAnswer,
	unmountApp,
} from '#ui/visual/app_harness.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

function readTheStateAgain() {
	window.dispatchEvent(new Event('blur'));
	window.dispatchEvent(new Event('focus'));
}

function reportAppState(name: string, state: string) {
	const instances = FIXTURE_INSTANCES.map((instance) =>
		instance.name === name
			? { ...instance, app: { state, since: null } }
			: instance
	);
	vi.mocked(fetchState).mockResolvedValue(stateAnswer(instances));
	readTheStateAgain();
}

const rowName = (name: string) =>
	page.getByRole('button', { name, exact: true });
const panel = () => page.getByRole('complementary');
const panelTitle = (name: string) => panel().getByRole('heading', { name });
const failureTitle = () =>
	page
		.getByRole('listitem')
		.getByText(/n'a pas démarré/)
		.first();

async function failARestart() {
	vi.mocked(postAction).mockResolvedValue(FAILED_ANSWER);
	await page.getByRole('button', { name: 'Redémarrer web-shop' }).click();
	await expect.element(failureTitle()).toBeVisible();
}

function focus(locator: { element: () => Element }) {
	(locator.element() as HTMLElement).focus();
}

beforeEach(() => {
	resetApi();
});

afterEach(() => {
	unmountApp();
});

describe('the focus of a control which goes away', () => {
	it('should move to the row name and not be taken back later', async () => {
		await mountApp(1440);
		const open = page.getByRole('link', { name: 'Ouvrir my-links' });
		focus(open);

		reportAppState('my-links', 'stopping');
		await expect.element(rowName('my-links')).toHaveFocus();
		await page.getByRole('searchbox').click();
		reportAppState('my-links', 'running');

		await expect.element(open).toBeVisible();
		await expect.element(page.getByRole('searchbox')).toHaveFocus();
	});

	it('should move to the main button of the panel after a failure', async () => {
		await mountApp(1440, '#instance=my-links');
		focus(panel().getByRole('button', { name: 'Redémarrer', exact: true }));

		reportAppState('my-links', 'failed');

		await expect
			.element(panel().getByRole('button', { name: 'Redémarrer my-links' }))
			.toHaveFocus();
	});
});

describe('the panel shown for another instance', () => {
	it('should take the focus, then give it to the row of that one', async () => {
		await mountApp(1440);
		await rowName('my-links').click();
		await expect.element(panelTitle('my-links')).toHaveFocus();

		await rowName('web-shop').click();
		await expect.element(panelTitle('web-shop')).toHaveFocus();
		await userEvent.keyboard('{Escape}');

		await expect.element(rowName('web-shop')).toHaveFocus();
	});
});

describe('closing a panel which did not open from a row', () => {
	const openTheDetail = () =>
		page.getByRole('button', { name: 'Voir le détail' }).click();

	it.each([1440, 1000])(
		'should give the focus to the row of the instance at %ipx',
		async (width) => {
			await mountApp(width);
			await failARestart();
			window.location.hash = '#instance=my-links';
			await expect.element(panelTitle('my-links')).toBeVisible();
			await openTheDetail();
			await expect.element(panelTitle('web-shop')).toBeVisible();
			await expect
				.element(page.getByRole('region', { name: 'Dernière action' }))
				.toHaveFocus();

			await userEvent.keyboard('{Escape}');

			await expect.element(rowName('web-shop')).toHaveFocus();
		}
	);

	it('should give the focus to the row after going back', async () => {
		await mountApp(1440);
		await rowName('my-links').click();
		await expect.element(panelTitle('my-links')).toHaveFocus();
		await rowName('web-shop').click();
		await expect.element(panelTitle('web-shop')).toHaveFocus();

		window.history.back();
		await expect.element(panelTitle('my-links')).toHaveFocus();
		await userEvent.keyboard('{Escape}');

		await expect.element(rowName('my-links')).toHaveFocus();
	});

	it('should give the focus to the row after the toast at 1000px', async () => {
		await mountApp(1000);
		await failARestart();
		await openTheDetail();
		await expect
			.element(page.getByRole('region', { name: 'Dernière action' }))
			.toHaveFocus();

		await userEvent.keyboard('{Escape}');

		await expect.element(rowName('web-shop')).toHaveFocus();
	});
});

describe('a journal which could not be read', () => {
	it('should be announced as such', async () => {
		vi.mocked(fetchLogs).mockResolvedValue(LOST_ANSWER);

		await mountApp(1440, '#instance=web-shop');

		await vi.waitFor(() =>
			expect(find('.shell > output').textContent).toMatch(/n'a pas pu être lu/)
		);
	});
});

describe('Escape while a toast stays', () => {
	it('should take the toast from anywhere on the page', async () => {
		await mountApp(1440);
		await failARestart();
		focus(rowName('blog'));

		await userEvent.keyboard('{Escape}');

		await expect.element(failureTitle()).not.toBeInTheDocument();
		await expect.element(rowName('blog')).toHaveFocus();
	});

	it('should take a toast which covers the panel before closing it', async () => {
		await mountApp(390);
		await failARestart();
		await rowName('my-links').click();
		// The panel slides in from outside the viewport.
		await vi.waitUntil(
			() => find('aside').getBoundingClientRect().right <= 390
		);
		const restart = panel().getByRole('button', {
			name: 'Redémarrer',
			exact: true,
		});
		focus(restart);

		await userEvent.keyboard('{Escape}');

		await expect.element(failureTitle()).not.toBeInTheDocument();
		await expect.element(restart).toHaveFocus();
	});

	it('should close an open menu and leave the toast', async () => {
		await mountApp(1440);
		await failARestart();
		await menuButtonOf('blog').click();
		await expect.element(menuItem('Copier le chemin')).toBeVisible();

		await userEvent.keyboard('{Escape}');

		await expect.element(menuItem('Copier le chemin')).not.toBeInTheDocument();
		await expect.element(failureTitle()).toBeVisible();
	});
});
