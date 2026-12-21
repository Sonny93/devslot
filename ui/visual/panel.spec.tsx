/** What the list and the panel show of the texts of ds, and what they read. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page } from 'vitest/browser';

import { fetchLogs, fetchState } from '#api.ts';
import {
	find,
	FIXTURE_INSTANCES,
	menuButtonOf,
	menuItem,
	mountApp,
	resetApi,
	stateAnswer,
	unmountApp,
} from '#ui/visual/app_harness.ts';
import { layoutDefects } from '#ui/visual/layout_checks.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const UNSAFE_LINKS = [
	'http://tracker.example.com/1',
	// oxlint-disable-next-line no-script-url -- the refused input under test
	'javascript:alert(1)',
];

const journal = () => page.getByRole('region', { name: 'Journal de web-shop' });

async function openWebShop() {
	await mountApp(1440, '#instance=web-shop');
	await expect.element(journal()).toBeVisible();
}

function readTheStateAgain() {
	window.dispatchEvent(new Event('blur'));
	window.dispatchEvent(new Event('focus'));
}

beforeEach(() => {
	resetApi();
});

afterEach(() => {
	unmountApp();
});

describe('a ticket link', () => {
	it.each(UNSAFE_LINKS)('should stay a text for %s', async (url) => {
		const instances = FIXTURE_INSTANCES.map((instance) =>
			instance.name === 'web-shop'
				? { ...instance, ticket: { url, host: 'tracker.example.com' } }
				: instance
		);
		vi.mocked(fetchState).mockResolvedValue(stateAnswer(instances));

		await mountApp(1440);

		await expect.element(page.getByText(url)).toBeVisible();
		expect(document.querySelector(`a[href="${url}"]`)).toBeNull();
		expect(
			page.getByRole('link', { name: /le ticket de web-shop sur/ }).query()
		).toBeNull();
	});
});

describe('the journal', () => {
	it('should show markup as the text it is', async () => {
		await openWebShop();

		await expect
			.element(
				journal().getByText('<script>alert(1)</script>', { exact: false })
			)
			.toBeVisible();
		expect(find('.log').querySelector('script')).toBeNull();
	});

	it('should not be read again by the read of the state', async () => {
		await openWebShop();
		const reads = vi.mocked(fetchState).mock.calls.length;

		readTheStateAgain();
		await vi.waitFor(() =>
			expect(vi.mocked(fetchState).mock.calls.length).toBeGreaterThan(reads)
		);

		expect(fetchLogs).toHaveBeenCalledTimes(1);
	});

	it('should be read again on demand', async () => {
		await openWebShop();

		await page.getByRole('button', { name: 'Relire le journal' }).click();

		await vi.waitFor(() => expect(fetchLogs).toHaveBeenCalledTimes(2));
	});
});

describe('the path of an instance', () => {
	it('should be copied from the menu of its row', async () => {
		const writeText = vi
			.spyOn(navigator.clipboard, 'writeText')
			.mockResolvedValue();
		await mountApp(1440);
		await menuButtonOf('web-shop').click();

		await menuItem('Copier le chemin').click();

		expect(writeText).toHaveBeenCalledWith('/home/sonny/dev/web-shop');
		await expect.element(page.getByText(/copié/).first()).toBeVisible();
		writeText.mockRestore();
	});
});

describe('a long path and a long address', () => {
	const path = `/home/sonny/dev/.worktrees/web-shop/${'x'.repeat(84)}`;
	const url = `http://${'web-shop-checkout-'.repeat(3)}098a.localhost:20200`;

	it.each([1440, 375])(
		'should each have the whole width under their label at %d',
		async (width) => {
			const instances = FIXTURE_INSTANCES.map((instance) =>
				instance.name === 'web-shop'
					? { ...instance, path, app_url: url }
					: instance
			);
			vi.mocked(fetchState).mockResolvedValue(stateAnswer(instances));

			await mountApp(width, '#instance=web-shop');

			const facts = find('aside .facts:has(.facts-wide)');
			const factsBox = facts.getBoundingClientRect();
			for (const value of facts.querySelectorAll('dd.facts-wide')) {
				const label = value.previousElementSibling as HTMLElement;
				expect(value.getBoundingClientRect().top).toBeGreaterThanOrEqual(
					label.getBoundingClientRect().bottom
				);
				expect(value.getBoundingClientRect().width).toBeGreaterThan(
					factsBox.width * 0.8
				);
			}
			expect(facts.querySelectorAll('dd.facts-wide')).toHaveLength(2);
			expect(facts.textContent).toContain(path);
			expect(layoutDefects(find('aside'))).toEqual([]);
		}
	);

	it('should copy the whole path', async () => {
		const writeText = vi
			.spyOn(navigator.clipboard, 'writeText')
			.mockResolvedValue();
		await mountApp(1440, '#instance=web-shop');

		await page.getByRole('button', { name: 'Copier le chemin' }).click();

		expect(writeText).toHaveBeenCalledWith('/home/sonny/dev/web-shop');
		writeText.mockRestore();
	});
});

describe('a panel taller than the screen', () => {
	it('should scroll on its own and stay in view beside the list', async () => {
		await mountApp(1440, '#instance=web-shop');
		await page.viewport(1440, 500);
		await expect.element(journal()).toBeVisible();
		const panel = find('aside');
		const content = find('[data-ms-slot="side-panel-content"]');

		find('main').scrollTo(0, find('main').scrollHeight);

		expect(panel.getBoundingClientRect().height).toBeLessThanOrEqual(500);
		expect(content.scrollHeight).toBeGreaterThan(content.clientHeight);
		expect(panel.getBoundingClientRect().top).toBe(
			find('[data-ms-slot="app-bar"]').getBoundingClientRect().bottom
		);
	});
});
