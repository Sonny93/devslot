/** The two filters of the list: by activity and by session. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import {
	find,
	FIXTURE_INSTANCES,
	mountApp,
	resetApi,
	unmountApp,
} from '#ui/visual/app_harness.ts';
import { layoutDefects } from '#ui/visual/layout_checks.ts';
import { axeViolations } from '#ui/visual/states.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const sessions = () => page.getByRole('radiogroup', { name: 'Sessions' });
const activity = () => page.getByRole('radiogroup', { name: 'Activité' });
const option = (group: ReturnType<typeof sessions>, name: string) =>
	group.getByRole('radio', { name, exact: true });
const choose = (group: ReturnType<typeof sessions>, name: string) =>
	group.getByText(name, { exact: true }).click();
const announced = () => find('output').textContent;
const shownNames = () =>
	[...document.querySelectorAll('[data-row-name]')].map(
		(row) => (row as HTMLElement).dataset.rowName
	);
const WITH_SESSION = FIXTURE_INSTANCES.filter(
	(instance) => instance.sessions.length > 0
).map((instance) => instance.name);

beforeEach(async () => {
	resetApi();
	await mountApp(1440);
});

afterEach(() => {
	unmountApp();
});

describe('the session filter', () => {
	it('should show the worktrees with a session, and their count', async () => {
		await choose(sessions(), 'Avec');

		expect(shownNames()).toHaveLength(WITH_SESSION.length);
		expect(shownNames()).toEqual(expect.arrayContaining(WITH_SESSION));
		await vi.waitFor(() =>
			expect(announced()).toContain(String(WITH_SESSION.length))
		);
	});

	it('should show the other worktrees without', async () => {
		await choose(sessions(), 'Sans');

		expect(shownNames()).toHaveLength(
			FIXTURE_INSTANCES.length - WITH_SESSION.length
		);
		expect(shownNames()).not.toContain(WITH_SESSION[0]);
	});

	it('should combine with the activity and the search', async () => {
		await choose(sessions(), 'Sans');
		await choose(activity(), 'En marche');
		await userEvent.fill(page.getByRole('searchbox'), 'links');

		expect(shownNames()).toEqual(['my-links']);
	});

	it.each([
		['Avec', () => option(activity(), 'Inactifs'), sessions],
		['Inactifs', () => option(sessions(), 'Avec'), activity],
	])(
		'should disable the choice that contradicts %s',
		async (chosen, contradicting, group) => {
			await choose(group(), chosen);

			await expect.element(contradicting()).toBeDisabled();
		}
	);

	it.each([1440, 375])(
		'should fit at %d, both filters named',
		async (width) => {
			unmountApp();
			await mountApp(width);

			await expect.element(activity()).toBeVisible();
			await expect.element(sessions()).toBeVisible();
			expect(layoutDefects(document.body)).toEqual([]);
			expect(await axeViolations()).toEqual([]);
		}
	);
});
