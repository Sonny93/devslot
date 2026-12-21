/** The project column and the header are the library's `Sidebar` and `AppBar`. */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import {
	animationsEnd,
	find,
	mountApp,
	resetApi,
	unmountApp,
} from '#ui/visual/app_harness.ts';
import type { Theme } from '#ui/visual/maquette.ts';
import { showApp } from '#ui/visual/states.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const NARROW = 500;
const WIDE = 1440;
const TOGGLE_NAME = 'Afficher la navigation';
const DRAWER = '[role="dialog"]';

const toggle = () => page.getByRole('button', { name: TOGGLE_NAME });
const drawer = () => page.getByRole('dialog');

async function openDrawer() {
	await toggle().click();
	await expect.element(drawer()).toBeVisible();
	await animationsEnd();
}

const rect = (selector: string) => find(selector).getBoundingClientRect();

beforeEach(() => {
	resetApi();
});

afterEach(() => {
	unmountApp();
});

describe('on a narrow screen', () => {
	it('should close the drawer on a choice of project', async () => {
		await mountApp(NARROW);
		await openDrawer();

		await drawer()
			.getByRole('button', { name: /^blog / })
			.click();

		await expect.element(drawer()).not.toBeInTheDocument();
		await expect.element(toggle()).toHaveFocus();
	});

	it('should close the drawer on Services', async () => {
		await mountApp(NARROW);
		await openDrawer();

		await drawer()
			.getByRole('link', { name: /^Services/ })
			.click();

		await expect.element(drawer()).not.toBeInTheDocument();
		expect(window.location.hash).toBe('#services');
	});

	it('should close the drawer on Escape and give the focus back to the toggle', async () => {
		await mountApp(NARROW);
		await openDrawer();

		await userEvent.keyboard('{Escape}');

		await expect.element(drawer()).not.toBeInTheDocument();
		await expect.element(toggle()).toHaveFocus();
	});

	it('should put the search on its own row, full width, under the brand', async () => {
		await mountApp(NARROW);

		const frame = rect('[data-ms-slot="input-frame"]');

		expect(frame.top).toBeGreaterThanOrEqual(
			rect('[data-ms-slot="app-bar-start"]').bottom
		);
		expect(frame.width).toBeGreaterThan(NARROW * 0.8);
	});
});

describe('on a wide screen', () => {
	it('should show the column without a toggle', async () => {
		await mountApp(WIDE);

		await expect.element(toggle()).not.toBeInTheDocument();
		await expect
			.element(page.getByRole('navigation', { name: 'Projets' }))
			.toBeVisible();
	});

	it('should centre the search at 300px in the header', async () => {
		await mountApp(WIDE);

		const frame = rect('[data-ms-slot="input-frame"]');

		expect(frame.width).toBe(300);
		expect(Math.abs(frame.left + frame.width / 2 - WIDE / 2)).toBeLessThan(2);
	});
});

describe('the monograms', () => {
	it('should give each project the initial of its name, in a stable colour', async () => {
		await mountApp(WIDE);
		const monograms = () =>
			[
				...find('[data-ms-slot="sidebar"]').querySelectorAll<HTMLElement>(
					'[data-ms-slot="sidebar-button"] [data-ms-slot="avatar"]'
				),
			].map((avatar) => [
				avatar.textContent,
				getComputedStyle(avatar).backgroundColor,
			]);
		const first = monograms();

		unmountApp();
		await mountApp(WIDE);

		expect(first.map(([initial]) => initial)).toEqual(['B', 'M', 'W']);
		expect(monograms()).toEqual(first);
		expect(new Set(first.map(([, color]) => color)).size).toBe(3);
	});
});

describe('the drawer', () => {
	it('should hold the whole column', async () => {
		await mountApp(NARROW);
		await openDrawer();

		const inside = drawer();

		await expect
			.element(inside.getByRole('button', { name: /^blog / }))
			.toBeVisible();
		await expect
			.element(inside.getByRole('combobox', { name: 'Langue' }))
			.toBeVisible();
		await vi.waitUntil(() => find(DRAWER).getBoundingClientRect().left === 0);
	});
});

describe('the header in English on a narrow screen', () => {
	it('should not let the freshness cover the brand', async () => {
		await mountApp(375, '', 'en');
		const brand = rect('.brand-name');
		const freshness = rect('.freshness');

		const isSeparate =
			brand.right <= freshness.left ||
			freshness.right <= brand.left ||
			brand.bottom <= freshness.top ||
			freshness.bottom <= brand.top;
		expect(isSeparate).toBe(true);
	});
});

const THEMES: readonly Theme[] = ['light', 'dark'];
const FOOTER = '[data-ms-slot="sidebar-footer"]';

/** A separator is a line on the top edge only: a control is boxed on its four sides. */
function separatorsAboveServices(footer: HTMLElement): number {
	const servicesTop = footer
		.querySelector<HTMLElement>('a[href="#services"]')
		?.getBoundingClientRect().top;
	if (servicesTop === undefined) {
		throw new Error('no Services link in the footer');
	}
	return [footer, ...footer.querySelectorAll<HTMLElement>('*')].filter(
		(element) => {
			const style = getComputedStyle(element);
			return (
				style.borderTopStyle !== 'none' &&
				parseFloat(style.borderTopWidth) > 0 &&
				parseFloat(style.borderBottomWidth) === 0 &&
				element.getBoundingClientRect().top <= servicesTop
			);
		}
	).length;
}

describe.each(THEMES)('the foot of the column, %s theme', (theme) => {
	it('should draw a single border between the projects and Services in a column', async () => {
		await showApp(WIDE, theme);

		expect(separatorsAboveServices(find(FOOTER))).toBe(1);
	});

	it('should draw a single border between the projects and Services in a drawer', async () => {
		await showApp(NARROW, theme);
		await openDrawer();

		expect(separatorsAboveServices(find(`${DRAWER} ${FOOTER}`))).toBe(1);
	});
});
