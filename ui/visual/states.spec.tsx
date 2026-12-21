import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page } from 'vitest/browser';

import {
	animationsEnd,
	find,
	resetApi,
	unmountApp,
} from '#ui/visual/app_harness.ts';
import { layoutDefects } from '#ui/visual/layout_checks.ts';
import {
	type ColorName,
	MOCKUP_COLORS,
	MOCKUP_GEOMETRY,
	type Theme,
	WIDTHS,
} from '#ui/visual/maquette.ts';
import {
	axeViolations,
	fail,
	loseTheServer,
	showApp,
	STATES,
} from '#ui/visual/states.ts';

const TOGGLE_NAME = 'Afficher la navigation';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const THEMES: readonly Theme[] = ['light', 'dark'];
const NARROW_WIDTH = 768;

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
			colorOf('[data-ms-slot="app-bar"]', 'background-color'),
			colorOf('[data-ms-slot="sidebar"]', 'background-color'),
			colorOf('body', 'color'),
			colorOf('.page-summary', 'color'),
			colorOf('[data-ms-slot="app-bar"]', 'border-bottom-color'),
			colorOf('.freshness', 'color'),
			colorOf(':root', '--ms-color-warning-ink'),
		];
		find('[data-ms-slot="app-bar-end"] button').focus({ focusVisible: true });
		actual.push(
			colorOf('[data-ms-slot="app-bar-end"] button', 'outline-color')
		);

		expect(actual).toEqual(
			expectedChannels(theme, [
				'page',
				'side',
				'side',
				'text',
				'subtle',
				'rule',
				'green',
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
			sidebarWidth: widthOf('[data-ms-slot="sidebar"]'),
			searchWidth: widthOf(
				'[data-ms-slot="app-bar"] [data-ms-slot="input-frame"]'
			),
			badgeSize: widthOf('.brand-mark'),
			mainPadding: `${styleOf('.content').paddingTop} ${styleOf('.content').paddingLeft}`,
			titleSize: styleOf('h1').fontSize,
			titleLineHeight: styleOf('h1').lineHeight,
			titleWeight: styleOf('h1').fontWeight,
			baseSize: styleOf('body').fontSize,
			baseLineHeight: styleOf('body').lineHeight,
			controlHeight: heightOf('[data-ms-slot="app-bar-end"] button'),
			controlRadius: styleOf('[data-ms-slot="app-bar-end"] button')
				.borderTopLeftRadius,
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

		await page.getByRole('button', { name: TOGGLE_NAME }).click();
		await expect.element(page.getByRole('dialog')).toBeVisible();
		await animationsEnd();
		await page.screenshot({ path: `out/drawer-${theme}.png` });

		expect(layoutDefects(find('[role="dialog"]'))).toEqual([]);
		expect(await axeViolations()).toEqual([]);
	});
});
