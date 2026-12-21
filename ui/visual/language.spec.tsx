/** Choosing the language changes the page in place and outlives a reload. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { LANGUAGE_STORAGE_KEY } from '#i18n/follow_language.ts';
import {
	find,
	menuButtonOf,
	menuItem,
	mountApp,
	reloadApp,
	resetApi,
	unmountApp,
} from '#ui/visual/app_harness.ts';

const TOGGLE_NAME = 'Afficher la navigation';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const WIDE = 1440;
const NARROW = 390;
const PANEL_HASH = '#instance=web-shop';

const selector = (name: string) => page.getByRole('combobox', { name });

/** The keyboard way of a closed list: typing the start of an option. */
async function typeInSelector(name: string, option: string) {
	const list = find('.side-language select');
	await expect.element(selector(name)).toBeVisible();
	list.focus();
	await userEvent.keyboard(option);
}

beforeEach(() => {
	resetApi();
});

afterEach(() => {
	unmountApp();
	vi.restoreAllMocks();
});

describe('choosing the language', () => {
	it('should translate the page and keep the filter, the search and the panel', async () => {
		await mountApp(WIDE, PANEL_HASH);
		await page.getByText('Inactifs', { exact: true }).click();
		await page.getByRole('searchbox').fill('web');
		const searchbox = page.getByRole('searchbox').element();
		const panel = find('aside');

		await typeInSelector('Langue', 'English');

		await expect.element(selector('Language')).toHaveValue('en');
		expect(document.documentElement.lang).toBe('en');
		expect(page.getByRole('searchbox').element()).toBe(searchbox);
		await expect.element(page.getByRole('searchbox')).toHaveValue('web');
		await expect
			.element(page.getByRole('radio', { name: 'Inactive' }))
			.toBeChecked();
		expect(find('aside')).toBe(panel);
		expect(window.location.hash).toBe(PANEL_HASH);
		expect(panel.textContent).toContain('Stop the app');
		expect(panel.textContent).not.toContain('Arrêter');
		await expect
			.element(page.getByRole('button', { name: 'Read again (the log)' }))
			.toBeVisible();
	});

	it('should drop what the page last announced', async () => {
		await mountApp(WIDE);
		await page.getByText('Inactifs', { exact: true }).click();
		const announcement = () => find('output.visually-hidden').textContent;
		await expect.poll(announcement).toContain('affichée');

		await typeInSelector('Langue', 'English');

		await expect.element(selector('Language')).toHaveValue('en');
		await expect.poll(announcement).toBe('');
	});

	it('should rename the open removal window with the browser language', async () => {
		const languages = vi
			.spyOn(navigator, 'languages', 'get')
			.mockReturnValue(['fr-FR']);
		await mountApp(WIDE, '', 'system');
		const name = 'my-links-old-ui-77e0';
		await menuButtonOf(name).click();
		await menuItem('Supprimer le worktree…').click();
		await expect
			.element(
				page.getByRole('dialog', { name: `Supprimer le worktree ${name} ?` })
			)
			.toBeVisible();

		languages.mockReturnValue(['en-US']);
		window.dispatchEvent(new Event('languagechange'));

		await expect
			.element(
				page.getByRole('dialog', { name: `Remove the worktree ${name}?` })
			)
			.toBeVisible();
	});

	it('should keep the choice after a reload', async () => {
		await mountApp(WIDE);
		await typeInSelector('Langue', 'English');

		await reloadApp(WIDE);

		await expect.element(selector('Language')).toHaveValue('en');
		expect(localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBe('en');
		expect(document.documentElement.lang).toBe('en');
	});

	it('should follow the browser when its languages change', async () => {
		const languages = vi
			.spyOn(navigator, 'languages', 'get')
			.mockReturnValue(['fr-CA']);
		await mountApp(WIDE, '', 'system');
		await expect.element(selector('Langue')).toHaveValue('system');

		languages.mockReturnValue(['en-US']);
		window.dispatchEvent(new Event('languagechange'));

		await expect.element(selector('Language')).toBeVisible();
		expect(document.documentElement.lang).toBe('en');
	});

	it('should offer the choice in the projects drawer on a narrow screen', async () => {
		await mountApp(NARROW);

		await page.getByRole('button', { name: TOGGLE_NAME }).click();

		await expect.element(selector('Langue')).toBeVisible();
	});
});
