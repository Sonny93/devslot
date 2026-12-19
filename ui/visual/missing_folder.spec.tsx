/** An instance whose folder is gone, in the whole interface. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page } from 'vitest/browser';

import { fetchRemovalPreview, fetchState } from '#api.ts';
import {
	FIXTURE_INSTANCES,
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

const removalWindow = () =>
	page.getByRole('dialog', { name: `Supprimer le worktree ${NAME} ?` });

function listTheFolderAsMissing() {
	const instances = FIXTURE_INSTANCES.map((instance) =>
		instance.name === NAME ? { ...instance, folder: 'missing' } : instance
	);
	vi.mocked(fetchState).mockResolvedValue(stateAnswer(instances));
	vi.mocked(fetchRemovalPreview).mockResolvedValue({
		status: 200,
		body: {
			ok: true,
			result: {
				folder: 'missing',
				branch: null,
				removable: true,
				blockers: [],
				digest: '9f2c4a1b7e3d0c55',
				remains: { containers: [], volumes: ['old_ui_data'], app: null },
				shared_databases: [],
			},
		},
	});
}

beforeEach(() => {
	resetApi();
});

afterEach(() => {
	unmountApp();
});

describe('an instance whose folder is missing', () => {
	beforeEach(async () => {
		listTheFolderAsMissing();
		await mountApp(1440);
	});

	it('should be marked in the list and offer only its removal', async () => {
		await expect.element(page.getByText('Dossier introuvable')).toBeVisible();

		await menuButtonOf(NAME).click();

		await expect.element(menuItem(/Supprimer le worktree/)).toBeVisible();
		expect(page.getByRole('menuitem').elements()).toHaveLength(1);
	});

	it('should list what is left before the removal', async () => {
		await menuButtonOf(NAME).click();

		await menuItem(/Supprimer le worktree/).click();

		await expect
			.element(removalWindow().getByText("Le dossier n'existe plus."))
			.toBeVisible();
		await expect
			.element(removalWindow().getByText('old_ui_data'))
			.toBeVisible();
	});
});

describe('a folder that goes missing while the panel is open', () => {
	it('should move the focus of a removed action to the title of the panel', async () => {
		await mountApp(1440, `#instance=${NAME}`);
		const action = find('.panel-actions button, .panel-actions a');
		action.focus();

		listTheFolderAsMissing();

		await vi.waitFor(
			() => expect(document.activeElement).toBe(find('aside h2')),
			{ timeout: 10_000 }
		);
	});

	it('should move the focus of the removed journal to the title of the panel', async () => {
		await mountApp(1440, `#instance=${NAME}`);
		await vi.waitFor(() => find('.section-controls button'));
		find('.section-controls button').focus();

		listTheFolderAsMissing();

		await vi.waitFor(
			() => expect(document.activeElement).toBe(find('aside h2')),
			{ timeout: 10_000 }
		);
	});
});
