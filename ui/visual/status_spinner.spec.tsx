/** The turning indicator of a state in transition, in the whole interface. */

import type {} from '@vitest/browser-playwright';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cdp } from 'vitest/browser';

import {
	find,
	mountApp,
	resetApi,
	unmountApp,
} from '#ui/visual/app_harness.ts';

vi.mock('#api.ts', async () => {
	const { apiMock } = await import('#ui/visual/api_mock.ts');
	return apiMock();
});

const STARTING_TEXT = 'Démarrage';
const ICON_SIZE_PX = 14;
const DESKTOP_WIDTH = 1440;

function startingPill(): HTMLElement {
	const pill = [...document.querySelectorAll<HTMLElement>('.status-pill')].find(
		(candidate) => candidate.textContent.startsWith(STARTING_TEXT)
	);
	if (!pill) {
		throw new Error('no starting instance in the list');
	}
	return pill;
}

const indicator = () =>
	find('.status-pill [data-ms-slot="spinner-icon"].status-spinner');

const animationNames = () =>
	indicator()
		.getAnimations()
		.map((animation) =>
			animation instanceof CSSAnimation ? animation.animationName : ''
		);

async function preferMotion(preference: 'no-preference' | 'reduce') {
	await cdp().send('Emulation.setEmulatedMedia', {
		features: [{ name: 'prefers-reduced-motion', value: preference }],
	});
}

beforeEach(() => {
	resetApi();
});

afterEach(async () => {
	unmountApp();
	await preferMotion('no-preference');
});

describe('a starting instance', () => {
	it('should turn a decorative ring beside its words, in their colour', async () => {
		await preferMotion('no-preference');

		await mountApp(DESKTOP_WIDTH);

		const pill = startingPill();
		expect(pill.querySelector('[role="status"]')).toBeNull();
		expect(indicator().closest('[aria-hidden="true"]')).not.toBeNull();
		expect(animationNames()).toEqual(['ms-spin']);
		expect(getComputedStyle(indicator()).color).toBe(
			getComputedStyle(pill).color
		);
		expect(getComputedStyle(indicator()).height).toBe(`${ICON_SIZE_PX}px`);
	});

	it('should pulse without turning when motion is reduced', async () => {
		await preferMotion('reduce');

		await mountApp(DESKTOP_WIDTH);

		expect(animationNames()).toEqual(['ms-pulse']);
	});
});
