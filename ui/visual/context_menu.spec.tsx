/** The menu of a row, opened by a right click or from the keyboard. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { postAction } from '#api.ts';
import {
	menuButtonOf,
	menuItem,
	mountApp,
	resetApi,
	unmountApp,
} from '#ui/visual/app_harness.ts';
import { axeViolations } from '#ui/visual/states.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const NAME = 'my-links';
const menu = () => page.getByRole('menu', { name: `Actions de ${NAME}` });
const nameButton = () => page.getByRole('button', { name: NAME, exact: true });
const rowOf = () => menuButtonOf(NAME).element().closest('li') as HTMLElement;
const entryTexts = () =>
	page
		.getByRole('menuitem')
		.elements()
		.map((entry) => entry.textContent);

function rightClick(target: Element, position?: { x: number; y: number }) {
	return userEvent.click(target, { button: 'right', position });
}

beforeEach(async () => {
	resetApi();
	await mountApp(1440);
});

afterEach(() => {
	unmountApp();
});

describe('a right click on a row', () => {
	it('should open the entries of the menu button at the pointer', async () => {
		await menuButtonOf(NAME).click();
		const expected = entryTexts();
		await userEvent.keyboard('{Escape}');
		const { left, top } = rowOf().getBoundingClientRect();

		await rightClick(rowOf(), { x: 4, y: 4 });

		await expect.element(menu()).toBeVisible();
		expect(entryTexts()).toEqual(expected);
		await vi.waitFor(() => {
			const box = menu().element().getBoundingClientRect();
			expect(Math.abs(box.left - (left + 4))).toBeLessThan(12);
			expect(Math.abs(box.top - (top + 4))).toBeLessThan(12);
		});
		expect(window.location.hash).toBe('');
		expect(await axeViolations({ region: { enabled: false } })).toEqual([]);
	});

	it('should run an entry like the menu button does', async () => {
		await rightClick(rowOf());

		await menuItem("Redémarrer l'app").click();

		expect(postAction).toHaveBeenCalledExactlyOnceWith(NAME, 'restart');
	});

	it('should disable the entries while an action runs', async () => {
		vi.mocked(postAction).mockReturnValue(new Promise(() => {}));
		await rightClick(rowOf(), { x: 4, y: 4 });
		await menuItem("Redémarrer l'app").click();

		await rightClick(rowOf(), { x: 4, y: 4 });

		await expect.element(menuItem("Redémarrer l'app")).toBeDisabled();
	});

	it('should give the focus back to the button of ⋯ after the removal window', async () => {
		const worktree = 'web-shop-checkout-098a';
		await rightClick(
			menuButtonOf(worktree).element().closest('li') as HTMLElement,
			{ x: 4, y: 4 }
		);
		await menuItem('Supprimer le worktree…').click();
		await expect.element(page.getByRole('dialog')).toBeVisible();

		await userEvent.keyboard('{Escape}');

		await expect.element(menuButtonOf(worktree)).toHaveFocus();
	});

	it('should leave the menu of the browser on a link', async () => {
		const event = new MouseEvent('contextmenu', {
			bubbles: true,
			cancelable: true,
		});

		rowOf().querySelector('a')?.dispatchEvent(event);

		expect(rowOf().querySelector('a')).not.toBeNull();
		expect(event.defaultPrevented).toBe(false);
		expect(page.getByRole('menu').query()).toBeNull();
	});
});

describe('a right click inside the ⋯ menu', () => {
	it('should not open a second menu', async () => {
		await menuButtonOf(NAME).click();

		await rightClick(menuItem('Copier le chemin').element());

		expect(page.getByRole('menu').elements()).toHaveLength(1);
	});
});

describe('the keyboard on the name of a row', () => {
	it.each(['{Shift>}{F10}{/Shift}', '{ContextMenu}'])(
		'should open the menu by the name with %s',
		async (keys) => {
			nameButton().element().focus();

			await userEvent.keyboard(keys);

			await expect.element(menu()).toBeVisible();
			await userEvent.keyboard('{Escape}');
			await expect.element(nameButton()).toHaveFocus();
		}
	);
});
