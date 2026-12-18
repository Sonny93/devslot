/** The Services page, in the whole interface. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { mountApp, resetApi, unmountApp } from '#ui/visual/app_harness.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const card = (name: string) => page.getByRole('region', { name, exact: true });

beforeEach(async () => {
	resetApi();
	await mountApp(1440, '#services');
});

afterEach(() => {
	unmountApp();
});

describe('the Services page', () => {
	it('should offer to open the mailbox and no other server', async () => {
		await expect
			.element(
				card('mailpit').getByRole('link', {
					name: 'Ouvrir mailpit (nouvel onglet)',
				})
			)
			.toHaveAttribute('href', 'http://localhost:20004/');
		expect(
			card('postgres')
				.getByRole('link', { name: /^Ouvrir/ })
				.query()
		).toBe(null);
		expect(card('postgres').getByRole('button').query()).toBe(null);
	});

	it('should open the panel of an instance that uses a server', async () => {
		await card('postgres')
			.getByRole('link', { name: 'my-links-old-ui-77e0' })
			.click();

		await expect
			.element(
				page.getByRole('complementary').getByRole('heading', {
					name: 'my-links-old-ui-77e0',
				})
			)
			.toBeVisible();
		await vi.waitFor(() =>
			expect(document.activeElement?.closest('aside')).not.toBeNull()
		);
		await userEvent.keyboard('{Escape}');
		await vi.waitFor(() =>
			expect(document.activeElement?.textContent).toBe('my-links-old-ui-77e0')
		);
	});
});
