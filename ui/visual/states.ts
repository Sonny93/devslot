/** The states of the interface, mounted by the visual suites in any language. */

import { t } from '@lingui/core/macro';
import axe from 'axe-core';
import { expect, vi } from 'vitest';
import { page } from 'vitest/browser';

import { fetchRemovalPreview, fetchState, postAction } from '#api.ts';
import {
	DONE_ANSWER,
	FAILED_ANSWER,
	find,
	FIXTURE_INSTANCES,
	LOST_ANSWER,
	type MountLanguage,
	menuButtonOf,
	menuItem,
	mountApp,
	REFUSED_PREVIEW,
	stateAnswer,
} from '#ui/visual/app_harness.ts';
import servicesOnly from '#ui/visual/fixtures/services_only.json' with { type: 'json' };
import type { Theme } from '#ui/visual/maquette.ts';

const FAILED_PANEL = '#instance=web-shop';

export async function showApp(
	width: number,
	theme: Theme,
	hash = '',
	language: MountLanguage = 'fr'
) {
	document.documentElement.classList.toggle('dark', theme === 'dark');
	await mountApp(width, hash, language);
}

export async function loseTheServer() {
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
	await page.getByText(t`Inactive`, { exact: true }).click();
}

async function emptyTheList() {
	await page.getByRole('searchbox').fill('aucune-instance');
}

async function openMenu() {
	await menuButtonOf('web-shop-checkout-098a').click();
	await expect.element(menuItem(new RegExp(t`Stop all`))).toBeVisible();
}

async function readTheJournal() {
	const name = 'web-shop';
	await expect
		.element(page.getByRole('region', { name: t`Log of ${name}` }))
		.toBeVisible();
}

function press(name: string) {
	return page.getByRole('button', { name }).click();
}

/** A toast keeps a name on one line, with non-breaking hyphens. */
async function showToast(message: string) {
	const text = new RegExp(message.replaceAll('-', '[-\\u2011]'));
	await expect.element(page.getByText(text).first()).toBeVisible();
}

async function succeed() {
	vi.mocked(postAction).mockResolvedValue(DONE_ANSWER);
	const name = 'my-links-fix-search-9c41';
	await press(`${t`Start`} ${name}`);
	await showToast(t`${name} running`);
}

export async function fail() {
	vi.mocked(postAction).mockResolvedValue(FAILED_ANSWER);
	const name = 'web-shop';
	await press(`${t`Restart`} ${name}`);
	await showToast(t`The app of ${name} did not start`);
}

async function loseTheAnswer() {
	vi.mocked(postAction).mockResolvedValue(LOST_ANSWER);
	const name = 'web-shop';
	await press(`${t`Restart`} ${name}`);
	await showToast(t`Unknown result for ${name}`);
}

async function openTheLastAction() {
	await fail();
	await press(t`View details`);
	await expect
		.element(page.getByRole('region', { name: t`Output of the last action` }))
		.toBeVisible();
	await vi.waitUntil(
		() => find('aside').getBoundingClientRect().right <= window.innerWidth
	);
}

function refuseTheRemoval() {
	vi.mocked(fetchRemovalPreview).mockResolvedValue(REFUSED_PREVIEW);
}

/** The library starts the fade two frames after the content is there. */
async function fadeStarted() {
	await expect
		.element(page.getByRole('dialog'))
		.toHaveAttribute('data-state', 'open');
}

async function openRemoval() {
	await menuButtonOf('my-links-old-ui-77e0').click();
	await menuItem(t`Remove the worktree…`).click();
	await expect
		.element(page.getByRole('dialog').getByRole('list'))
		.toBeVisible();
	await fadeStarted();
}

async function scrollToOwnServices() {
	const heading = page.getByRole('heading', {
		name: t`Services of a single instance`,
	});
	await expect.element(heading).toBeVisible();
	heading.element().scrollIntoView();
}

export type State = {
	name: string;
	arrange?: () => void;
	hash?: string;
	reach?: () => Promise<void>;
	axeRules?: axe.RuleObject;
};

export const STATES: readonly State[] = [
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

export async function axeViolations(rules: axe.RuleObject = {}) {
	const { violations } = await axe.run(document.body, { rules });
	return violations.map(
		({ id, nodes }) => `${id}: ${nodes.map((node) => node.target).join(' ')}`
	);
}
