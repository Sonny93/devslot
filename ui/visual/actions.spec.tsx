/** The actions of a row and what they answer, in the whole interface. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { type Answer, fetchState, postAction } from '#api.ts';
import {
	DONE_ANSWER,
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
import servicesOnly from '#ui/visual/fixtures/services_only.json' with { type: 'json' };

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const STOPPED = 'my-links-fix-search-9c41';
/** Longer than the 5 s a toast that closes by itself stays. */
const AFTER_A_TOAST_CLOSES_MS = 6000;

const startButton = () =>
	page.getByRole('button', { name: `Démarrer ${STOPPED}` });
const restartButton = () =>
	page.getByRole('button', { name: 'Redémarrer web-shop' });
const toastTitle = (text: RegExp) =>
	page.getByRole('listitem').getByText(text).first();
const failureTitle = () => toastTitle(/n'a pas démarré/);
const wait = (milliseconds: number) =>
	new Promise((resolve) => setTimeout(resolve, milliseconds));

/** The server reports the stopped instance running from the next read on. */
function reportItRunning() {
	const instances = FIXTURE_INSTANCES.map((instance) =>
		instance.name === STOPPED
			? { ...instance, app: { state: 'running', since: null } }
			: instance
	);
	vi.mocked(fetchState).mockResolvedValue(stateAnswer(instances));
}

async function failARestart() {
	vi.mocked(postAction).mockResolvedValue(FAILED_ANSWER);
	await restartButton().click();
	await expect.element(failureTitle()).toBeVisible();
}

beforeEach(async () => {
	resetApi();
	await mountApp(1440);
});

afterEach(() => {
	unmountApp();
});

describe('an action of a row', () => {
	it('should be sent once and shown pending on a double click', async () => {
		vi.mocked(postAction).mockReturnValue(new Promise<Answer>(() => {}));

		await userEvent.dblClick(startButton());

		expect(postAction).toHaveBeenCalledExactlyOnceWith(STOPPED, 'start');
		await expect.element(startButton()).toHaveAttribute('aria-disabled');
		expect(find(`[data-row-name="${STOPPED}"]`).closest('li')?.ariaBusy).toBe(
			'true'
		);
	});

	it('should mark the panel of its instance busy', async () => {
		vi.mocked(postAction).mockReturnValue(new Promise<Answer>(() => {}));
		await restartButton().click();

		await page.getByRole('button', { name: 'web-shop', exact: true }).click();

		await vi.waitFor(() =>
			expect(find('.panel-content').ariaBusy).toBe('true')
		);
	});

	it('should keep the focus when its button becomes a link', async () => {
		reportItRunning();
		vi.mocked(fetchState).mockResolvedValueOnce(stateAnswer());
		(startButton().element() as HTMLElement).focus();

		await userEvent.keyboard('{Enter}');

		await expect
			.element(page.getByRole('link', { name: `Ouvrir ${STOPPED}` }))
			.toHaveFocus();
	});

	it('should give the focus back to the button of its menu', async () => {
		vi.mocked(postAction).mockResolvedValue(DONE_ANSWER);
		await menuButtonOf('my-links').click();

		await menuItem("Arrêter l'app").click();

		await expect.element(toastTitle(/arrêtée/)).toBeVisible();
		await expect.element(menuButtonOf('my-links')).toHaveFocus();
	});

	it('should be chosen in its menu with the keyboard alone', async () => {
		(menuButtonOf('my-links').element() as HTMLElement).focus();
		await userEvent.keyboard('{Enter}');
		await expect.element(menuItem("Redémarrer l'app")).toHaveFocus();

		await userEvent.keyboard('{ArrowDown}{Enter}');

		expect(postAction).toHaveBeenCalledExactlyOnceWith('my-links', 'stop');
	});
});

describe('an instance without app', () => {
	const NAME = servicesOnly.name;
	const startServices = () =>
		page.getByRole('button', { name: `Démarrer les services ${NAME}` });
	const reportServices = (isRunning: boolean) =>
		stateAnswer([
			{ ...servicesOnly, services_running: isRunning },
			...FIXTURE_INSTANCES,
		]);

	it('should lose its button, not the focus, once its services run', async () => {
		vi.mocked(fetchState).mockResolvedValue(reportServices(false));
		window.dispatchEvent(new Event('focus'));
		await expect.element(startServices()).toBeVisible();
		(startServices().element() as HTMLElement).focus();
		vi.mocked(fetchState).mockResolvedValue(reportServices(true));

		await userEvent.keyboard('{Enter}');

		await expect
			.element(toastTitle(new RegExp(`^Services de .* démarrés$`)))
			.toBeVisible();
		await expect.element(startServices()).not.toBeInTheDocument();
		await expect
			.element(page.getByRole('button', { name: NAME, exact: true }))
			.toHaveFocus();
	});

	it('should give the focus to the panel title once its button is gone', async () => {
		vi.mocked(fetchState).mockResolvedValue(reportServices(false));
		window.dispatchEvent(new Event('focus'));
		await expect.element(startServices()).toBeVisible();
		window.location.hash = `#instance=${NAME}`;
		const panel = page.getByRole('complementary', { name: NAME });
		const button = panel.getByRole('button', {
			name: `Démarrer les services ${NAME}`,
		});
		await expect.element(button).toBeVisible();
		(button.element() as HTMLElement).focus();
		vi.mocked(fetchState).mockResolvedValue(reportServices(true));

		await userEvent.keyboard('{Enter}');

		await expect.element(button).not.toBeInTheDocument();
		await expect
			.element(panel.getByRole('heading', { level: 2, name: NAME }))
			.toHaveFocus();
	});
});

describe('the toast of an action', () => {
	it(
		'should close by itself after a success',
		{ timeout: 15_000 },
		async () => {
			await startButton().click();
			await expect.element(toastTitle(/en marche/)).toBeVisible();

			await wait(AFTER_A_TOAST_CLOSES_MS);

			expect(document.querySelector('[data-tone="success"]')).toBeNull();
		}
	);

	it('should stay after a failure', { timeout: 15_000 }, async () => {
		await failARestart();

		await wait(AFTER_A_TOAST_CLOSES_MS);

		await expect.element(failureTitle()).toBeVisible();
		await expect
			.element(toastTitle(/port 20200 is already in use/))
			.toBeVisible();
	});

	it('should open the panel on the last action of a failure', async () => {
		await failARestart();

		await page.getByRole('button', { name: 'Voir le détail' }).click();

		await expect
			.element(
				page.getByRole('region', { name: 'Sortie de la dernière action' })
			)
			.toHaveTextContent('pnpm dev Error: port 20200 is already in use');
		await expect
			.element(page.getByRole('region', { name: 'Dernière action' }))
			.toHaveFocus();
	});

	it('should give the focus to the row when that panel closes', async () => {
		await failARestart();
		await page.getByRole('button', { name: 'Voir le détail' }).click();
		await expect
			.element(page.getByRole('region', { name: 'Dernière action' }))
			.toHaveFocus();

		await userEvent.keyboard('{Escape}');

		await expect
			.element(page.getByRole('button', { name: 'web-shop', exact: true }))
			.toHaveFocus();
	});

	it('should be replaced by the next result of the instance', async () => {
		await failARestart();
		vi.mocked(postAction).mockResolvedValue(DONE_ANSWER);

		await restartButton().click();

		await expect.element(toastTitle(/redémarrée/)).toBeVisible();
		await expect.element(failureTitle()).not.toBeInTheDocument();
	});

	it('should warn, and not fail, when the answer is lost', async () => {
		vi.mocked(postAction).mockResolvedValue(LOST_ANSWER);

		await restartButton().click();

		await expect.element(toastTitle(/Résultat inconnu/)).toBeVisible();
		expect(document.querySelector('[data-tone="warning"]')).not.toBeNull();
		expect(document.querySelector('[data-tone="error"]')).toBeNull();
	});
});

describe('the title of a toast', () => {
	it.each([1440, 500])('should fit on one line at %ipx', async (width) => {
		await page.viewport(width, 900);

		await failARestart();

		const title = find('[data-ms-slot="toaster-message"]');
		expect(title.getBoundingClientRect().height).toBeLessThanOrEqual(
			parseFloat(getComputedStyle(title).lineHeight) + 1
		);
	});
});
