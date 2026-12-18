import axe from 'axe-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page } from 'vitest/browser';

import { fetchRemovalPreview, fetchState, postAction } from '#api.ts';
import {
	animationsEnd,
	DONE_ANSWER,
	FAILED_ANSWER,
	find,
	FIXTURE_INSTANCES,
	LOST_ANSWER,
	menuButtonOf,
	menuItem,
	mountApp,
	REFUSED_PREVIEW,
	resetApi,
	stateAnswer,
	unmountApp,
} from '#ui/visual/app_harness.ts';
import servicesOnly from '#ui/visual/fixtures/services_only.json' with { type: 'json' };
import { layoutDefects } from '#ui/visual/layout_checks.ts';
import {
	type ColorName,
	MOCKUP_COLORS,
	MOCKUP_GEOMETRY,
	type Theme,
	WIDTHS,
} from '#ui/visual/maquette.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const THEMES: readonly Theme[] = ['light', 'dark'];
const NARROW_WIDTH = 768;
const FAILED_PANEL = '#instance=web-shop';

async function showApp(width: number, theme: Theme, hash = '') {
	document.documentElement.classList.toggle('dark', theme === 'dark');
	await mountApp(width, hash);
}

async function loseTheServer() {
	vi.mocked(fetchState).mockResolvedValue(LOST_ANSWER);
	window.dispatchEvent(new Event('blur'));
	window.dispatchEvent(new Event('focus'));
	await expect.element(page.getByRole('main').getByRole('alert')).toBeVisible();
}

/** The same instances, the app of `blog` taken away. */
function removeAnApp() {
	const instances = FIXTURE_INSTANCES.map(({ app, ...instance }) =>
		instance.name === 'blog' ? instance : { ...instance, app }
	);
	vi.mocked(fetchState).mockResolvedValue(stateAnswer(instances));
}

/** An instance without app whose own services run, beside the others. */
function addServicesOnly() {
	vi.mocked(fetchState).mockResolvedValue(
		stateAnswer([servicesOnly, ...FIXTURE_INSTANCES])
	);
}

async function filterInactive() {
	await page.getByText('Inactifs', { exact: true }).click();
}

async function emptyTheList() {
	await page.getByRole('searchbox').fill('aucune-instance');
}

async function openMenu() {
	await menuButtonOf('web-shop-checkout-098a').click();
	await expect.element(menuItem(/Tout arrêter/)).toBeVisible();
}

async function readTheJournal() {
	await expect
		.element(page.getByRole('region', { name: 'Journal de web-shop' }))
		.toBeVisible();
}

function press(name: string) {
	return page.getByRole('button', { name }).click();
}

async function showToast(text: RegExp) {
	await expect.element(page.getByText(text).first()).toBeVisible();
}

async function succeed() {
	vi.mocked(postAction).mockResolvedValue(DONE_ANSWER);
	await press('Démarrer my-links-fix-search-9c41');
	await showToast(/en marche$/);
}

async function fail() {
	vi.mocked(postAction).mockResolvedValue(FAILED_ANSWER);
	await press('Redémarrer web-shop');
	await showToast(/n'a pas démarré/);
}

async function loseTheAnswer() {
	vi.mocked(postAction).mockResolvedValue(LOST_ANSWER);
	await press('Redémarrer web-shop');
	await showToast(/Résultat inconnu/);
}

async function openTheLastAction() {
	await fail();
	await press('Voir le détail');
	await expect
		.element(page.getByRole('region', { name: /dernière action/ }))
		.toBeVisible();
	await vi.waitUntil(
		() => find('aside').getBoundingClientRect().right <= window.innerWidth
	);
}

function refuseTheRemoval() {
	vi.mocked(fetchRemovalPreview).mockResolvedValue(REFUSED_PREVIEW);
}

async function openRemoval() {
	await menuButtonOf('my-links-old-ui-77e0').click();
	await menuItem(/Supprimer le worktree/).click();
	await expect
		.element(page.getByRole('dialog').getByRole('list'))
		.toBeVisible();
}

async function scrollToOwnServices() {
	const heading = page.getByRole('heading', { name: /Services propres/ });
	await expect.element(heading).toBeVisible();
	heading.element().scrollIntoView();
}

type State = {
	name: string;
	arrange?: () => void;
	hash?: string;
	reach?: () => Promise<void>;
	axeRules?: axe.RuleObject;
};

const STATES: readonly State[] = [
	{ name: 'normal' },
	{ name: 'not-answering', reach: loseTheServer },
	{ name: 'no-app', arrange: removeAnApp },
	{ name: 'services-only', arrange: addServicesOnly },
	{
		name: 'services-only-panel',
		arrange: addServicesOnly,
		hash: '#instance=demo-shop-08c5',
	},
	{ name: 'filter-inactive', reach: filterInactive },
	{ name: 'empty-list', reach: emptyTheList },
	{
		name: 'menu-open',
		reach: openMenu,
		// The library draws the menu at the end of the body, outside every
		// landmark: a best practice of axe, not a WCAG criterion.
		axeRules: { region: { enabled: false } },
	},
	{ name: 'panel-failed', hash: FAILED_PANEL, reach: readTheJournal },
	{ name: 'row-selected-running', hash: '#instance=my-links' },
	{ name: 'panel-last-action', reach: openTheLastAction },
	{ name: 'toast-success', reach: succeed },
	{ name: 'toast-failure', reach: fail },
	{ name: 'toast-unknown', reach: loseTheAnswer },
	{ name: 'removal-accepted', reach: openRemoval },
	{ name: 'removal-refused', arrange: refuseTheRemoval, reach: openRemoval },
	{ name: 'services', hash: '#services' },
	{ name: 'services-own', hash: '#services', reach: scrollToOwnServices },
];

/** Any CSS colour as the four channels the browser paints. */
function channelsOf(color: string): string {
	const context = document.createElement('canvas').getContext('2d');
	if (!context) {
		throw new Error('no canvas');
	}
	context.fillStyle = color;
	context.fillRect(0, 0, 1, 1);
	return context.getImageData(0, 0, 1, 1).data.join(',');
}

function colorOf(selector: string, property: string): string {
	return channelsOf(
		getComputedStyle(find(selector)).getPropertyValue(property)
	);
}

function expectedChannels(theme: Theme, names: readonly ColorName[]) {
	return names.map((name) => channelsOf(MOCKUP_COLORS[theme][name]));
}

async function axeViolations(rules: axe.RuleObject = {}) {
	const { violations } = await axe.run(document.body, { rules });
	return violations.map(
		({ id, nodes }) => `${id}: ${nodes.map((node) => node.target).join(' ')}`
	);
}

beforeEach(() => {
	resetApi();
});

afterEach(() => {
	unmountApp();
});

describe.each(STATES)('state $name', (state) => {
	const { name, arrange, hash, reach, axeRules } = state;

	describe.each(THEMES)('%s theme', (theme) => {
		it.each(WIDTHS)('should lay out without defect at %ipx', async (width) => {
			arrange?.();
			await showApp(width, theme, hash);
			await reach?.();
			await animationsEnd();

			await page.screenshot({ path: `out/${name}-${width}-${theme}.png` });

			expect(layoutDefects(document.body)).toEqual([]);
			expect(await axeViolations(axeRules)).toEqual([]);
		});
	});
});

describe.each(THEMES)('colours of the mock-up, %s theme', (theme) => {
	it('should paint the shell with them', async () => {
		await showApp(1440, theme);
		const actual = [
			colorOf('body', 'background-color'),
			colorOf('.topbar', 'background-color'),
			colorOf('.sidebar', 'background-color'),
			colorOf('.search', 'background-color'),
			colorOf('body', 'color'),
			colorOf('.side-entry:not([aria-current])', 'color'),
			colorOf('.page-summary', 'color'),
			colorOf('.topbar', 'border-bottom-color'),
			colorOf('.freshness', 'color'),
			colorOf('.side-entry[aria-current]', 'background-color'),
			colorOf(':root', '--ms-color-warning-ink'),
		];
		find('.refresh-button').focus({ focusVisible: true });
		actual.push(colorOf('.refresh-button', 'outline-color'));

		expect(actual).toEqual(
			expectedChannels(theme, [
				'page',
				'side',
				'side',
				'surface',
				'text',
				'muted',
				'subtle',
				'rule',
				'green',
				'selected',
				'orange',
				'focus',
			])
		);
	});

	it('should paint a toast with them', async () => {
		await showApp(1440, theme);
		await fail();
		await animationsEnd();
		const content = '[data-ms-slot="toaster-content"]';

		expect([
			colorOf(content, 'background-color'),
			colorOf(content, 'border-top-color'),
		]).toEqual(expectedChannels(theme, ['overlay', 'strongRule']));
		expect(
			getComputedStyle(find('[data-ms-slot="toaster-item"]')).boxShadow
		).toContain('16px 40px');
	});

	it('should paint the failure with them', async () => {
		await showApp(1440, theme);
		await loseTheServer();
		await animationsEnd();

		expect([
			colorOf('.freshness', 'color'),
			colorOf('.banner', 'background-color'),
			colorOf('.banner button', 'background-color'),
		]).toEqual(expectedChannels(theme, ['red', 'redSoft', 'primary']));
	});
});

describe('geometry of the mock-up at 1440px', () => {
	const widthOf = (selector: string) =>
		find(selector).getBoundingClientRect().width;
	const heightOf = (selector: string) =>
		find(selector).getBoundingClientRect().height;
	const styleOf = (selector: string) => getComputedStyle(find(selector));

	it('should size the shell like it', async () => {
		await showApp(1440, 'light');

		expect({
			sidebarWidth: widthOf('.sidebar'),
			searchWidth: widthOf('.search'),
			badgeSize: widthOf('.brand-mark'),
			mainPadding: `${styleOf('.content').paddingTop} ${styleOf('.content').paddingLeft}`,
			titleSize: styleOf('h1').fontSize,
			titleLineHeight: styleOf('h1').lineHeight,
			titleWeight: styleOf('h1').fontWeight,
			baseSize: styleOf('body').fontSize,
			baseLineHeight: styleOf('body').lineHeight,
			controlHeight: heightOf('.refresh-button'),
			controlRadius: styleOf('.refresh-button').borderTopLeftRadius,
		}).toEqual({
			sidebarWidth: MOCKUP_GEOMETRY.sidebarWidth,
			searchWidth: MOCKUP_GEOMETRY.searchWidth,
			badgeSize: MOCKUP_GEOMETRY.badgeSize,
			mainPadding: MOCKUP_GEOMETRY.mainPadding,
			titleSize: MOCKUP_GEOMETRY.titleSize,
			titleLineHeight: MOCKUP_GEOMETRY.titleLineHeight,
			titleWeight: MOCKUP_GEOMETRY.titleWeight,
			baseSize: MOCKUP_GEOMETRY.baseSize,
			baseLineHeight: MOCKUP_GEOMETRY.baseLineHeight,
			controlHeight: MOCKUP_GEOMETRY.controlHeight,
			controlRadius: MOCKUP_GEOMETRY.controlRadius,
		});
	});

	it('should size the panel and the banner like it', async () => {
		await showApp(1440, 'light', '#instance=web-shop');
		await loseTheServer();
		await animationsEnd();

		expect({
			panelWidth: widthOf('aside'),
			panelRadius: styleOf('.banner').borderTopLeftRadius,
		}).toEqual({
			panelWidth: MOCKUP_GEOMETRY.panelWidth,
			panelRadius: MOCKUP_GEOMETRY.panelRadius,
		});
	});
});

describe('the panel of the selected instance', () => {
	it.each([1100, 390])('should lie over the page at %ipx', async (width) => {
		await showApp(width, 'light', '#instance=web-shop');

		await page.screenshot({ path: `out/panel-${width}-light.png` });

		expect(layoutDefects(find('aside'))).toEqual([]);
		expect(await axeViolations()).toEqual([]);
	});
});

describe('the projects on a narrow screen', () => {
	it.each(THEMES)('should open in a drawer, %s theme', async (theme) => {
		await showApp(NARROW_WIDTH - 1, theme);

		await page.getByRole('button', { name: 'Projets' }).click();
		await expect.element(page.getByRole('dialog')).toBeVisible();
		await animationsEnd();
		await page.screenshot({ path: `out/drawer-${theme}.png` });

		expect(layoutDefects(find('[role="dialog"]'))).toEqual([]);
		expect(await axeViolations()).toEqual([]);
	});
});
