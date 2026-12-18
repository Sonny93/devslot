/**
 * The English page has no mock-up: its layout (M1 to M4, M7) and axe (M8) are
 * measured on every state, in the light theme.
 */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { page } from 'vitest/browser';

import { animationsEnd, resetApi, unmountApp } from '#ui/visual/app_harness.ts';
import { layoutDefects } from '#ui/visual/layout_checks.ts';
import { WIDTHS } from '#ui/visual/maquette.ts';
import { axeViolations, showApp, STATES } from '#ui/visual/states.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

beforeEach(() => {
	resetApi();
});

afterEach(() => {
	unmountApp();
});

describe.each(STATES)('state $name in English', (state) => {
	const { name, arrange, hash, reach, axeRules } = state;

	it.each(WIDTHS)('should lay out without defect at %ipx', async (width) => {
		arrange?.();
		await showApp(width, 'light', hash, 'en');
		await reach?.();
		await animationsEnd();

		await page.screenshot({ path: `out/en-${name}-${width}-light.png` });

		expect(layoutDefects(document.body)).toEqual([]);
		expect(await axeViolations(axeRules)).toEqual([]);
	});
});
