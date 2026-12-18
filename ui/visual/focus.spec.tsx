import '#theme/styles.ts';

import { type Root as ReactRoot, createRoot } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { type Answer, fetchState } from '#api.ts';
import { Root } from '#root.tsx';
import { createQueryClient } from '#state/query_client.ts';
import fixture from './fixtures/maquette.json' with { type: 'json' };

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const READ_ANSWER: Answer = {
	status: 200,
	body: { ok: true, result: { ui_version: 1, ...fixture } },
};
const LOST_ANSWER: Answer = { status: 0, body: null };

let reactRoot: ReactRoot | undefined;

async function showApp(width: number, hash = '') {
	await page.viewport(width, 900);
	window.location.hash = hash;
	const container = document.createElement('div');
	document.body.append(container);
	reactRoot = createRoot(container);
	reactRoot.render(<Root client={createQueryClient()} />);
	await expect.element(page.getByText(/À jour, lu à/)).toBeVisible();
}

function readNow() {
	window.dispatchEvent(new Event('blur'));
	window.dispatchEvent(new Event('focus'));
}

const searchField = () => page.getByRole('searchbox');
const banner = () => page.getByRole('main').getByRole('alert');

beforeEach(() => {
	vi.mocked(fetchState).mockReset().mockResolvedValue(READ_ANSWER);
});

afterEach(() => {
	reactRoot?.unmount();
	document.body.replaceChildren();
});

describe('the focus around the panel', () => {
	it.each([1400, 1000])(
		'should go back to what had it when the panel closes at %ipx',
		async (width) => {
			await showApp(width);
			await searchField().click();
			window.location.hash = '#instance=web-shop';
			await expect.element(page.getByRole('complementary')).toBeVisible();

			await userEvent.keyboard('{Escape}');

			await expect.element(searchField()).toHaveFocus();
		}
	);

	it('should go to the page when the panel loaded open is closed', async () => {
		await showApp(1400, '#instance=web-shop');

		await page.getByRole('button', { name: 'Fermer le panneau' }).click();

		await expect.element(page.getByRole('main')).toHaveFocus();
	});

	it('should not reach what the panel covers below 1200px', async () => {
		await showApp(1000, '#instance=web-shop');
		await expect.element(page.getByRole('complementary')).toBeVisible();

		const header = document.querySelector('header');

		await vi.waitUntil(() => header?.inert === true);
		expect(document.querySelector('main')?.inert).toBe(true);
	});
});

describe('the page going under the panel', () => {
	it('should hand the focus it holds to the panel', async () => {
		await showApp(1400, '#instance=web-shop');
		await expect.element(page.getByRole('complementary')).toBeVisible();
		await searchField().click();

		await page.viewport(1000, 900);

		await expect
			.element(page.getByRole('button', { name: 'Fermer le panneau' }))
			.toHaveFocus();
	});

	it('should say in the panel that the server stopped answering', async () => {
		await showApp(1000, '#instance=web-shop');
		await expect.element(page.getByRole('complementary')).toBeVisible();

		vi.mocked(fetchState).mockResolvedValue(LOST_ANSWER);
		readNow();

		await expect
			.element(page.getByRole('complementary').getByText(/ne répond plus/))
			.toBeInTheDocument();
	});
});

describe('the focus when the server stops answering', () => {
	it('should stay on Actualiser, then on the page once the banner goes', async () => {
		await showApp(1400);
		const refresh = page.getByRole('button', { name: 'Actualiser' });
		(refresh.element() as HTMLElement).focus();
		vi.mocked(fetchState).mockResolvedValue(LOST_ANSWER);
		readNow();
		await expect.element(banner()).toBeVisible();
		await expect.element(refresh).toHaveFocus();

		vi.mocked(fetchState).mockResolvedValue(READ_ANSWER);
		await page.getByRole('button', { name: 'Réessayer' }).click();

		await expect.element(page.getByRole('main')).toHaveFocus();
	});
});

describe('the search shortcut', () => {
	it('should leave the focus in the open drawer', async () => {
		await showApp(500);
		await page.getByRole('button', { name: 'Projets' }).click();
		await expect.element(page.getByRole('dialog')).toBeVisible();

		// The drawer takes the focus once it has opened.
		const isInDrawer = () =>
			Boolean(document.activeElement?.closest('[role="dialog"]'));
		await vi.waitUntil(isInDrawer);

		await userEvent.keyboard('{Control>}k{/Control}');

		expect(isInDrawer()).toBe(true);
	});
});
