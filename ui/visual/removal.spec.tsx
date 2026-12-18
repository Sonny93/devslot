/** The removal window, in the whole interface. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import {
	type Answer,
	fetchRemovalPreview,
	fetchState,
	postRemoval,
} from '#api.ts';
import {
	FIXTURE_INSTANCES,
	LOST_ANSWER,
	REFUSED_PREVIEW,
	REMOVED_ANSWER,
	find,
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

const NAME = 'my-links-old-ui-77e0';
const DIGEST = '9f2c4a1b7e3d0c55';

const removalWindow = () =>
	page.getByRole('dialog', {
		name: `Supprimer le worktree ${NAME} ?`,
	});
const confirmButton = () =>
	removalWindow().getByRole('button', { name: `Supprimer ${NAME}` });
const windowButton = (name: string) =>
	removalWindow().getByRole('button', { name, exact: true });
const toastText = (text: RegExp) =>
	page.getByRole('listitem').getByText(text).first();

async function openFromMenu() {
	await menuButtonOf(NAME).click();
	await menuItem(/Supprimer le worktree/).click();
	await expect.element(removalWindow()).toBeVisible();
}

/** A removal the test ends when it wants to. */
function holdTheRemoval() {
	let end: (answer: Answer) => void = () => {};
	vi.mocked(postRemoval).mockReturnValue(
		new Promise<Answer>((resolve) => {
			end = resolve;
		})
	);
	return (answer: Answer) => {
		end(answer);
	};
}

/** The server no longer lists the instance from the next read on. */
function reportItGone() {
	const instances = FIXTURE_INSTANCES.filter(({ name }) => name !== NAME);
	vi.mocked(fetchState).mockResolvedValue(stateAnswer(instances));
}

beforeEach(async () => {
	resetApi();
	await mountApp(1440);
});

afterEach(() => {
	unmountApp();
});

describe('the removal window', () => {
	it('should keep the focus inside and give it back to the menu on Escape', async () => {
		await openFromMenu();
		await expect.element(confirmButton()).toBeVisible();

		await userEvent.tab();
		await userEvent.tab();
		await userEvent.tab();
		const isFocusInside = find('[role="dialog"]').contains(
			document.activeElement
		);
		await userEvent.keyboard('{Escape}');

		expect(isFocusInside).toBe(true);
		await expect.element(removalWindow()).not.toBeInTheDocument();
		await expect.element(menuButtonOf(NAME)).toHaveFocus();
		expect(postRemoval).not.toHaveBeenCalled();
	});

	it('should open from the panel and give the focus back to its button', async () => {
		await page.getByRole('button', { name: NAME, exact: true }).click();
		const opener = page.getByRole('button', {
			name: 'Supprimer le worktree…',
		});
		await opener.click();
		await expect.element(removalWindow()).toBeVisible();

		await windowButton('Annuler').click();

		await expect.element(removalWindow()).not.toBeInTheDocument();
		await expect.element(opener).toHaveFocus();
	});

	it('should read a new preview each time it opens', async () => {
		await openFromMenu();
		await windowButton('Annuler').click();

		await openFromMenu();

		await vi.waitFor(() =>
			expect(fetchRemovalPreview).toHaveBeenCalledTimes(2)
		);
	});

	it('should send the digest once, then close and leave the focus on the page', async () => {
		const end = holdTheRemoval();
		await openFromMenu();
		await userEvent.dblClick(confirmButton());
		reportItGone();

		end(REMOVED_ANSWER);

		await expect.element(removalWindow()).not.toBeInTheDocument();
		await expect.element(toastText(/supprimé, branche/)).toBeVisible();
		await vi.waitFor(() => expect(document.activeElement).toBe(find('main')));
		expect(postRemoval).toHaveBeenCalledExactlyOnceWith(NAME, DIGEST);
	});

	it('should leave no address of the removed instance behind its panel', async () => {
		const end = holdTheRemoval();
		await page.getByRole('button', { name: NAME, exact: true }).click();
		await page.getByRole('button', { name: 'Supprimer le worktree…' }).click();
		await confirmButton().click();
		reportItGone();

		end(REMOVED_ANSWER);

		await expect.element(toastText(/supprimé, branche/)).toBeVisible();
		await vi.waitFor(() => expect(window.location.hash).toBe(''));
		await vi.waitFor(() => expect(document.activeElement).toBe(find('main')));
	});

	it('should report a removal whose window was closed', async () => {
		const end = holdTheRemoval();
		await openFromMenu();
		await confirmButton().click();
		await windowButton('Fermer').click();
		await expect.element(removalWindow()).not.toBeInTheDocument();

		end(LOST_ANSWER);

		await expect.element(toastText(/Résultat inconnu/)).toBeVisible();
	});

	it('should show the new preview when the worktree changed', async () => {
		vi.mocked(postRemoval).mockResolvedValue({
			status: 409,
			body: { ok: false, result: { outcome: 'refused', code: 'changed' } },
		});
		await openFromMenu();

		await confirmButton().click();

		await expect
			.element(
				removalWindow()
					.getByText(/Voici le nouvel aperçu/)
					.first()
			)
			.toBeVisible();
		await expect.element(confirmButton()).toBeVisible();
		expect(fetchRemovalPreview).toHaveBeenCalledTimes(2);
	});

	it('should offer no removal when devslot would refuse it', async () => {
		vi.mocked(fetchRemovalPreview).mockResolvedValue(REFUSED_PREVIEW);

		await openFromMenu();

		await expect
			.element(removalWindow().getByText(/2 commits introuvables/))
			.toBeVisible();
		await expect.element(confirmButton()).not.toBeInTheDocument();
		await expect.element(windowButton('Fermer')).toBeVisible();
	});

	it('should say why nothing was read and offer to read again', async () => {
		vi.mocked(fetchRemovalPreview).mockResolvedValue(LOST_ANSWER);
		await openFromMenu();

		await windowButton("Relire l'aperçu").click();

		await vi.waitFor(() =>
			expect(fetchRemovalPreview).toHaveBeenCalledTimes(2)
		);
	});
});

describe('the main checkout', () => {
	it('should offer no removal in its menu or its panel', async () => {
		await menuButtonOf('web-shop').click();
		await expect.element(menuItem(/Copier le chemin/)).toBeVisible();
		const entry = menuItem(/Supprimer le worktree/).query();
		await userEvent.keyboard('{Escape}');

		await page.getByRole('button', { name: 'web-shop', exact: true }).click();

		expect(entry).toBeNull();
		await expect.element(page.getByText(/il ne se supprime pas/)).toBeVisible();
		expect(document.querySelector('[data-remove-button]')).toBeNull();
	});
});
