/** The repositories of the machine, their folders and the last landing. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { fetchRemovalPreview, fetchState, postRemoval } from '#api.ts';
import { buildPreview } from '#removal/preview_factory.ts';
import {
	animationsEnd,
	find,
	menuButtonOf,
	menuItem,
	mountApp,
	resetApi,
	unmountApp,
} from '#ui/visual/app_harness.ts';
import { layoutDefects } from '#ui/visual/layout_checks.ts';
import { axeViolations } from '#ui/visual/states.ts';
import fixture from './fixtures/inventory.json' with { type: 'json' };

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const WIDE = 1440;
const NARROW = 375;
const PROJECT_ENTRY = /^my-links /;

function answer(listing: object = fixture.listing) {
	vi.mocked(fetchState).mockResolvedValue({
		status: 200,
		body: { ok: true, result: { ui_version: 1, ...fixture, listing } },
	});
}

const sidebar = () => page.elementLocator(find('[data-ms-slot="sidebar"]'));
const main = () => page.getByRole('main');

const FOLD = /projets? à configurer$/;
const FOLDED_NAMES: readonly string[] = [
	String(/^infra/),
	String(/^api perso/),
];

const fold = () => sidebar().getByRole('button', { name: FOLD });

async function openProject(name: RegExp) {
	if (FOLDED_NAMES.includes(String(name))) await fold().click();
	await sidebar().getByRole('button', { name }).click();
}

const rowOf = (title: string) =>
	Array.from(document.querySelectorAll<HTMLElement>('.row-static')).find(
		(row) => row.querySelector('.row-title')?.textContent === title
	)!;

const removeItem = () => menuItem(/^Supprimer/);
const dialog = () => page.getByRole('dialog');
const removeLeftover = () =>
	main().getByRole('button', { name: 'Supprimer… ancien-import' });

function answerPreview(overrides: object) {
	vi.mocked(fetchRemovalPreview).mockResolvedValue({
		status: 200,
		body: { ok: true, result: buildPreview(overrides) },
	});
}

beforeEach(() => {
	resetApi();
	answer();
});

afterEach(() => {
	unmountApp();
});

describe('the project column', () => {
	it('should give the state and the worktrees of each project', async () => {
		await mountApp(WIDE);

		const textOf = (name: RegExp) => () =>
			sidebar().getByRole('button', { name }).element().textContent;
		await expect.poll(textOf(PROJECT_ENTRY)).toMatch(/prêt.*5 worktrees/);
	});

	it('should name the other repositories once asked', async () => {
		await mountApp(WIDE);
		const disclosure = sidebar().getByRole('button', {
			name: /autres dépôts$/,
		});
		await expect.element(disclosure).toHaveAttribute('aria-expanded', 'false');

		await disclosure.click();

		await expect.element(sidebar().getByText('dotfiles')).toBeVisible();
	});

	it('should say when the walk left folders unread', async () => {
		answer({ ...fixture.listing, projects_partial: true });

		await mountApp(WIDE);

		await expect.element(sidebar().getByText(/^Liste partielle/)).toBeVisible();
	});
});

describe('the projects to configure', () => {
	const entry = () => sidebar().getByRole('button', { name: /^infra/ });

	it('should be folded and counted', async () => {
		await mountApp(WIDE);

		await expect.element(fold()).toHaveTextContent('2 projets à configurer');
		await expect.element(fold()).toHaveAttribute('aria-expanded', 'false');
		await expect.element(entry()).not.toBeInTheDocument();
	});

	it('should open from the keyboard on entries without their state', async () => {
		await mountApp(WIDE);
		fold().element().focus();

		await userEvent.keyboard('{Enter}');

		await expect.element(entry()).toBeVisible();
		expect(entry().element().textContent).not.toContain('à configurer');
	});

	it('should show those a search finds, with nothing to toggle', async () => {
		await mountApp(WIDE);

		await userEvent.fill(page.getByRole('searchbox'), 'infra');

		const found = sidebar().getByRole('group', {
			name: '1 projet à configurer',
		});
		await expect
			.element(found.getByRole('button', { name: /^infra/ }))
			.toBeVisible();
		await expect.element(fold()).not.toBeInTheDocument();
	});

	it('should be open when no other project is listed', async () => {
		const projects = fixture.listing.projects.filter(
			(project) => project.name === 'infra'
		);
		answer({ ...fixture.listing, instances: [], projects });

		await mountApp(WIDE);

		await expect.element(entry()).toBeVisible();
	});

	it('should leave in the list a project that has a folder', async () => {
		const clone = {
			id: 'checkout.0000000000000001',
			kind: 'clone',
			path: '/home/sonny/dev/.lots/one/infra',
			branch: 'main',
			instance: null,
		};
		const projects = fixture.listing.projects.map((project) =>
			project.name === 'infra' ? { ...project, checkouts: [clone] } : project
		);
		answer({ ...fixture.listing, projects });

		await mountApp(WIDE);

		await expect
			.poll(() => entry().element().textContent)
			.toContain('à configurer');
		await expect.element(fold()).toHaveTextContent('1 projet à configurer');
	});
});

describe('the help of the project column', () => {
	const trigger = () =>
		page.getByRole('button', { name: 'Expliquer les groupes de projets' });
	const help = () =>
		page.getByRole('dialog', { name: 'Les groupes de la colonne' });

	it('should explain the three groups', async () => {
		await mountApp(WIDE);

		await trigger().click();

		await expect.element(help().getByText('Autres dépôts')).toBeVisible();
		await expect
			.element(help().getByText('Projets à configurer'))
			.toBeVisible();
		await animationsEnd();
		expect(layoutDefects(document.body)).toEqual([]);
		expect(await axeViolations()).toEqual([]);
	});

	it('should close on Escape and give the focus back', async () => {
		await mountApp(WIDE);
		await trigger().click();
		await expect.element(help()).toBeVisible();

		await userEvent.keyboard('{Escape}');

		await expect.element(help()).not.toBeInTheDocument();
		await expect.element(trigger()).toHaveFocus();
	});

	it('should open inside the drawer of a narrow screen', async () => {
		await mountApp(NARROW);
		await page.getByRole('button', { name: 'Afficher la navigation' }).click();

		await trigger().click();

		await expect.element(help().getByText('Autres dépôts')).toBeVisible();
		await animationsEnd();
		expect(layoutDefects(document.body)).toEqual([]);
	});
});

describe('the page of all projects', () => {
	it('should count the folders without instance and open their project', async () => {
		await mountApp(WIDE);

		await main()
			.getByRole('button', { name: /5 autres dossiers/ })
			.click();

		await expect
			.element(page.getByRole('heading', { level: 1 }))
			.toHaveTextContent('my-links');
		await expect.element(main()).toHaveFocus();
	});
});

describe('a search', () => {
	it('should announce the folders of the project shown, not the machine', async () => {
		await mountApp(WIDE);
		await openProject(PROJECT_ENTRY);

		await userEvent.fill(page.getByRole('searchbox'), 'ancien');

		await expect
			.poll(() => document.body.textContent)
			.toContain('1 instance affichée, 1 autre dossier');
	});

	it('should show the other repositories it finds, with nothing to toggle', async () => {
		await mountApp(WIDE);

		await userEvent.fill(page.getByRole('searchbox'), 'dotfiles');

		await expect.element(sidebar().getByText('dotfiles')).toBeVisible();
		await expect
			.element(sidebar().getByRole('button', { name: /autres? dépôts?$/ }))
			.not.toBeInTheDocument();
	});
});

describe('the page of a project', () => {
	it('should list its folders without instance, worktrees first', async () => {
		await mountApp(WIDE);

		await openProject(PROJECT_ENTRY);

		const titles = Array.from(
			document.querySelectorAll('.row-static .row-title'),
			(title) => title.textContent
		);
		expect(titles).toEqual([
			'essai-tri',
			'.lots/lot-04/my-links',
			'ancien-import',
			'a traiter',
			'export-csv',
		]);
	});

	it('should give the last landing', async () => {
		await mountApp(WIDE);

		await openProject(PROJECT_ENTRY);

		await expect.element(main().getByText(/^Dernière livraison/)).toBeVisible();
	});

	it('should offer to copy the path of an unregistered worktree and to remove it', async () => {
		await mountApp(WIDE);
		await openProject(PROJECT_ENTRY);

		await menuButtonOf('essai-tri').click();

		await expect.element(menuItem('Copier le chemin')).toBeVisible();
		await expect.element(removeItem()).toBeVisible();
	});

	it('should remove an unregistered worktree under its identifier', async () => {
		await mountApp(WIDE);
		await openProject(PROJECT_ENTRY);

		await menuButtonOf('essai-tri').click();
		await removeItem().click();
		await dialog().getByRole('button', { name: 'Supprimer essai-tri' }).click();

		expect(fetchRemovalPreview).toHaveBeenCalledWith(
			'checkout.88e7712a8c225b08',
			expect.any(AbortSignal)
		);
		expect(postRemoval).toHaveBeenCalledWith(
			'checkout.88e7712a8c225b08',
			'9f2c4a1b7e3d0c55'
		);
	});

	it('should offer a repair and no removal behind a broken link', async () => {
		await mountApp(WIDE);

		await openProject(PROJECT_ENTRY);

		const row = rowOf('export-csv');
		expect(row.textContent).toContain(
			'git worktree repair /home/sonny/dev/.worktrees/my-links/export-csv'
		);
		expect(
			Array.from(row.querySelectorAll('button'), (button) => button.textContent)
		).toEqual(['Copier la commande pour export-csv']);
	});

	it('should remove an empty leftover once its preview is read', async () => {
		answerPreview({ branch: null, instance: null, empty_folders: 3 });
		await mountApp(WIDE);
		await openProject(PROJECT_ENTRY);

		await removeLeftover().click();
		await expect
			.element(dialog().getByText('3 dossiers vides supprimés'))
			.toBeVisible();
		await dialog()
			.getByRole('button', { name: 'Supprimer ancien-import' })
			.click();

		expect(postRemoval).toHaveBeenCalledWith(
			'checkout.1938174448b2e447',
			'9f2c4a1b7e3d0c55'
		);
	});

	it('should give the command that takes back a leftover of another user', async () => {
		answerPreview({
			path: "/home/me/it's here",
			removable: false,
			blockers: [{ code: 'foreign_owner', path: "/home/me/it's here/db" }],
		});
		await mountApp(WIDE);
		await openProject(PROJECT_ENTRY);

		await removeLeftover().click();

		await expect
			.element(
				dialog().getByText(`sudo chown -R "$USER" '/home/me/it'\\''s here'`, {
					exact: true,
				})
			)
			.toBeVisible();
		await expect
			.element(
				dialog().getByRole('button', { name: 'Supprimer ancien-import' })
			)
			.not.toBeInTheDocument();
	});

	it('should only give the command of a leftover that holds files', async () => {
		await mountApp(WIDE);

		await openProject(PROJECT_ENTRY);

		const row = rowOf('a traiter');
		expect(row.textContent).toContain(
			'ds worktree rm --id 1e34bf3fb2aef60c --force'
		);
		expect(
			Array.from(row.querySelectorAll('button'), (button) => button.textContent)
		).toEqual(['Copier la commande pour a traiter']);
	});

	it('should have no axe violation on the folder rows and the removal window of a leftover', async () => {
		answerPreview({ branch: null, instance: null, empty_folders: 3 });
		await mountApp(WIDE);
		await openProject(PROJECT_ENTRY);
		await animationsEnd();
		const onTheRows = await axeViolations();

		await removeLeftover().click();
		await expect
			.element(dialog().getByText('3 dossiers vides supprimés'))
			.toBeVisible();
		await animationsEnd();

		expect(onTheRows).toEqual([]);
		expect(await axeViolations()).toEqual([]);
	});

	it('should give the command that configures a project', async () => {
		await mountApp(WIDE);

		await openProject(/^infra/);

		await expect
			.element(main().getByText('cd /home/sonny/dev/infra && ds init'))
			.toBeVisible();
	});

	it('should tell two repositories of the same name apart', async () => {
		await mountApp(WIDE);

		await openProject(/^api perso/);

		await expect
			.element(main().getByText(/Deux dépôts s’appellent api/))
			.toBeVisible();
	});
});

describe('an instance behind a broken link', () => {
	const INSTANCE = 'my-links-old-ui-77e0';

	function answerABrokenInstance() {
		const projects = fixture.listing.projects.map((project) => ({
			...project,
			checkouts: project.checkouts.map((checkout) =>
				checkout.instance === INSTANCE
					? { ...checkout, kind: 'broken_link' }
					: checkout
			),
		}));
		answer({ ...fixture.listing, projects });
	}

	it('should offer no removal in its menu', async () => {
		answerABrokenInstance();
		await mountApp(WIDE);

		await menuButtonOf(INSTANCE).click();

		await expect.element(menuItem('Copier le chemin')).toBeVisible();
		await expect.element(removeItem()).not.toBeInTheDocument();
	});

	it('should give the repair command in place of the removal in its panel', async () => {
		answerABrokenInstance();

		await mountApp(WIDE, `#instance=${INSTANCE}`);

		const panel = page.elementLocator(find('aside'));
		await expect
			.element(panel.getByText(/^git worktree repair /))
			.toBeVisible();
		await expect
			.element(panel.getByRole('button', { name: /^Supprimer/ }))
			.not.toBeInTheDocument();
	});
});

/** The project column is a drawer on a narrow screen. */
async function openProjectFrom(width: number, name: RegExp) {
	if (width > NARROW) {
		await openProject(name);
		return;
	}
	await page.getByRole('button', { name: 'Afficher la navigation' }).click();
	const drawer = page.getByRole('dialog');
	if (FOLDED_NAMES.includes(String(name))) {
		await drawer.getByRole('button', { name: FOLD }).click();
	}
	await drawer.getByRole('button', { name }).click();
	await vi.waitUntil(() => !document.querySelector('[role="dialog"]'));
	await animationsEnd();
}

describe.each([NARROW, 900, WIDE])('at %d pixels', (width) => {
	it('should lay out the open fold without defect or axe violation', async () => {
		await mountApp(width);

		await openProjectFrom(width, /^infra/);
		if (width === NARROW) {
			await page
				.getByRole('button', { name: 'Afficher la navigation' })
				.click();
		}
		await animationsEnd();

		expect(page.getByRole('button', { name: FOLD }).element()).toHaveAttribute(
			'aria-expanded',
			'true'
		);
		expect(layoutDefects(document.body)).toEqual([]);
		expect(await axeViolations()).toEqual([]);
	});

	it('should lay out all the projects without defect', async () => {
		await mountApp(width);

		expect(layoutDefects(document.body)).toEqual([]);
	});

	it.each([
		['a project', PROJECT_ENTRY],
		['a project to configure', /^infra/],
		['a namesake', /^api perso/],
	])('should lay out the page of %s without defect', async (_page, name) => {
		await mountApp(width);

		await openProjectFrom(width, name);

		expect(layoutDefects(document.body)).toEqual([]);
	});
});
