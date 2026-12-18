import '#theme/styles.ts';

import axe from 'axe-core';
import { type Root as ReactRoot, createRoot } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page } from 'vitest/browser';

import { type Answer, fetchState } from '#api.ts';
import { Root } from '#root.tsx';
import { createQueryClient } from '#state/query_client.ts';
import { layoutDefects } from '#ui/visual/layout_checks.ts';
import {
	type ColorName,
	MOCKUP_COLORS,
	MOCKUP_GEOMETRY,
	type Theme,
	WIDTHS,
} from '#ui/visual/maquette.ts';
import fixture from './fixtures/maquette.json' with { type: 'json' };

vi.mock('#api.ts', () => ({ fetchState: vi.fn<typeof fetchState>() }));

const VIEWPORT_HEIGHT = 900;
const THEMES: readonly Theme[] = ['light', 'dark'];
const NARROW_WIDTH = 768;
const READ_ANSWER: Answer = {
	status: 200,
	body: { ok: true, result: { ui_version: 1, ...fixture } },
};
const LOST_ANSWER: Answer = { status: 0, body: null };

let reactRoot: ReactRoot | undefined;

function find(selector: string): HTMLElement {
	const element = document.querySelector<HTMLElement>(selector);
	if (!element) {
		throw new Error(`nothing matches ${selector}`);
	}
	return element;
}

async function showApp(width: number, theme: Theme, hash = '') {
	await page.viewport(width, VIEWPORT_HEIGHT);
	window.location.hash = hash;
	document.documentElement.classList.toggle('dark', theme === 'dark');
	const container = document.createElement('div');
	document.body.append(container);
	reactRoot = createRoot(container);
	reactRoot.render(<Root client={createQueryClient()} />);
	await expect.element(page.getByText(/À jour, lu à/)).toBeVisible();
	if (hash) {
		// The panel slides in from outside the viewport.
		await vi.waitUntil(
			() => find('aside').getBoundingClientRect().right <= width
		);
	}
	await animationsEnd();
}

/** Fades and slides of the library, which would be measured half way. */
async function animationsEnd() {
	await Promise.all(
		document.getAnimations().map((animation) => animation.finished)
	);
}

async function loseTheServer() {
	vi.mocked(fetchState).mockResolvedValue(LOST_ANSWER);
	window.dispatchEvent(new Event('blur'));
	window.dispatchEvent(new Event('focus'));
	await expect.element(page.getByRole('main').getByRole('alert')).toBeVisible();
	await animationsEnd();
}

const STATES = [
	{ name: 'normal', reach: async () => {} },
	{ name: 'not-answering', reach: loseTheServer },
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

async function axeViolations() {
	const { violations } = await axe.run(document.body);
	return violations.map(
		({ id, nodes }) => `${id}: ${nodes.map((node) => node.target).join(' ')}`
	);
}

beforeEach(() => {
	vi.mocked(fetchState).mockReset().mockResolvedValue(READ_ANSWER);
});

afterEach(() => {
	reactRoot?.unmount();
	document.body.replaceChildren();
});

describe.each(STATES)('state $name', ({ name, reach }) => {
	describe.each(THEMES)('%s theme', (theme) => {
		it.each(WIDTHS)('should lay out without defect at %ipx', async (width) => {
			await showApp(width, theme);
			await reach();

			await page.screenshot({ path: `out/${name}-${width}-${theme}.png` });

			expect(layoutDefects(document.body)).toEqual([]);
			expect(await axeViolations()).toEqual([]);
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

	it('should paint the failure with them', async () => {
		await showApp(1440, theme);
		await loseTheServer();

		expect([
			colorOf('.freshness', 'color'),
			colorOf('[role="alert"]', 'background-color'),
			colorOf('[role="alert"] button', 'background-color'),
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

		expect({
			panelWidth: widthOf('aside'),
			panelRadius: styleOf('[role="alert"]').borderTopLeftRadius,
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
