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
