/**
 * Captures the built mockup and checks each captured state. Run it after
 * `pnpm mockup:build`: it serves the files itself, on a free loopback port.
 */

import { mkdir, readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const BUILT_FOLDER = fileURLToPath(new URL('../out/mockup/', import.meta.url));
const CAPTURE_FOLDER = fileURLToPath(new URL('../maquette/', import.meta.url));
const AXE_PATH = createRequire(import.meta.url).resolve('axe-core/axe.min.js');
const LOOPBACK = '127.0.0.1';
/* The real interface and its sandbox. */
const RESERVED_PORTS = [19999, 29999];
const DESKTOP = { width: 1440, height: 900 };
const PHONE = { width: 390, height: 844 };
const CHECKED_WIDTHS = [1280, 1024, 768, 500];
const JPEG_QUALITY = 90;
const RENDER_DELAY_MS = 400;
const CONTENT_TYPES = {
	'.html': 'text/html; charset=utf-8',
	'.js': 'text/javascript; charset=utf-8',
	'.css': 'text/css; charset=utf-8',
};

async function serveFile(request, response) {
	const { pathname } = new URL(request.url, 'http://mockup');
	const relative = normalize(pathname === '/' ? '/index.html' : pathname);
	try {
		const content = await readFile(join(BUILT_FOLDER, relative));
		response.writeHead(200, {
			'Content-Type': CONTENT_TYPES[extname(relative)] ?? 'text/plain',
		});
		response.end(content);
	} catch {
		response.writeHead(404).end();
	}
}

async function startServer() {
	const server = createServer((request, response) => {
		void serveFile(request, response);
	});
	await new Promise((resolve) => server.listen(0, LOOPBACK, resolve));
	const { port } = server.address();
	if (RESERVED_PORTS.includes(port)) {
		server.close();
		return startServer();
	}
	return { server, origin: `http://${LOOPBACK}:${port}` };
}

async function settle(page) {
	await page.waitForTimeout(RENDER_DELAY_MS);
	await page.evaluate(() =>
		Promise.all(
			document
				.getAnimations()
				.filter((animation) => animation.effect?.getTiming().iterations === 1)
				.map((animation) => animation.finished.catch(() => null))
		)
	);
}

function watchProblems(page, origin) {
	const problems = [];
	page.on('console', (message) => {
		if (['error', 'warning'].includes(message.type())) {
			problems.push(`console ${message.type()}: ${message.text()}`);
		}
	});
	page.on('pageerror', (error) => problems.push(`page error: ${error}`));
	page.on('request', (request) => {
		const url = request.url();
		if (!url.startsWith(origin) && !url.startsWith('data:')) {
			problems.push(`request outside the page: ${url}`);
		}
	});
	return problems;
}

async function openState(browser, origin, options) {
	const {
		viewport = DESKTOP,
		theme = 'light',
		locale = 'fr-FR',
		isPartial = false,
		isCapture = true,
	} = options;
	const context = await browser.newContext({
		viewport,
		locale,
		colorScheme: theme,
	});
	await context.addInitScript((flags) => Object.assign(window, flags), {
		__CAPTURE__: isCapture,
		__PARTIAL__: isPartial,
	});
	const page = await context.newPage();
	const problems = watchProblems(page, origin);
	await page.goto(`${origin}/index.html`);
	await page.locator('.freshness.tone-ok').waitFor({ state: 'attached' });
	await settle(page);
	return { page, context, problems };
}

async function defectsOf(page) {
	const layout = await page.evaluate(() => window.__layoutDefects());
	await page.addScriptTag({ path: AXE_PATH });
	const violations = await page.evaluate(async () => {
		const report = await window.axe.run(document);
		return report.violations.map(
			({ id, nodes }) =>
				`axe ${id}: ${nodes.map((node) => node.target.join(' ')).join(', ')}`
		);
	});
	return [...layout, ...violations];
}

/** The column and the main part scroll on their own: the window grows. */
async function growToContent(page) {
	const hidden = await page.evaluate(() => {
		const scrolled = document.querySelectorAll(
			'main, [data-ms-slot="sidebar-content"]'
		);
		return Math.max(
			0,
			...[...scrolled].map(
				(element) => element.scrollHeight - element.clientHeight
			)
		);
	});
	const { width, height } = page.viewportSize();
	await page.setViewportSize({ width, height: height + hidden });
	await settle(page);
}

async function openDrawer(page) {
	await page.getByRole('button', { name: /navigation/i }).click();
	await page.getByRole('dialog').waitFor();
	await settle(page);
}

async function chooseProject(page, name) {
	const isNarrow = page.viewportSize().width < 768;
	if (isNarrow) {
		await openDrawer(page);
	}
	const scope = isNarrow
		? page.getByRole('dialog')
		: page.locator('[data-ms-slot="sidebar"]');
	await scope.getByRole('button', { name }).first().click();
	await settle(page);
}

async function openRemoval(page, folder) {
	await page
		.getByRole('button', { name: new RegExp(`Supprimer… ${folder}`) })
		.click();
	await page.getByRole('dialog').waitFor();
	await settle(page);
}

const myLinks = async (page) => {
	await chooseProject(page, /^my-links/);
	await growToContent(page);
};

const unfoldOthers = async (page) => {
	await page.getByRole('button', { name: /autres dépôts/ }).click();
	await growToContent(page);
};

const acceptedRemoval = async (page) => {
	await chooseProject(page, /^my-links/);
	await openRemoval(page, 'ancien-import');
};

const worktreeRemoval = async (page) => {
	await chooseProject(page, /^my-links/);
	await page.getByRole('button', { name: /essai-tri/ }).click();
	await page.getByRole('menuitem', { name: /Supprimer le worktree/ }).click();
	await page.getByRole('dialog').waitFor();
	await page.locator('.removal-summary').waitFor();
	await settle(page);
};

const refusedRemoval = async (page) => {
	await chooseProject(page, /^blog/);
	await openRemoval(page, '9-pages-fond');
};

const project = (name) => (page) => chooseProject(page, name);

const CAPTURES = [
	{ name: 'tous-light', act: growToContent },
	{ name: 'tous-dark', theme: 'dark', act: growToContent },
	{ name: 'my-links-light', act: myLinks },
	{ name: 'my-links-dark', theme: 'dark', act: myLinks },
	{ name: 'autres-depots-light', isPartial: true, act: unfoldOthers },
	{ name: 'infra-light', act: project(/^infra/) },
	{ name: 'blog-light', act: project(/^blog/) },
	{ name: 'api-clients-light', act: project(/^api clients/) },
	{ name: 'suppression-acceptee-light', act: acceptedRemoval },
	{ name: 'suppression-acceptee-dark', theme: 'dark', act: acceptedRemoval },
	{ name: 'suppression-refusee-light', act: refusedRemoval },
	{ name: 'suppression-worktree-light', act: worktreeRemoval },
	{ name: 'my-links-en-light', locale: 'en-US', act: myLinks },
	{ name: 'telephone-my-links-light', viewport: PHONE, act: myLinks },
	{
		name: 'telephone-my-links-dark',
		viewport: PHONE,
		theme: 'dark',
		act: myLinks,
	},
	{ name: 'telephone-tiroir-light', viewport: PHONE, act: openDrawer },
	{
		name: 'telephone-suppression-light',
		viewport: PHONE,
		act: acceptedRemoval,
	},
	{
		name: 'my-links-1100-light',
		viewport: { width: 1100, height: 900 },
		act: myLinks,
	},
	...CHECKED_WIDTHS.map((width) => ({
		name: `my-links-${width}`,
		viewport: { width, height: 900 },
		act: myLinks,
		isSaved: false,
	})),
	{ name: 'bandeau', isCapture: false, isSaved: false },
	{
		name: 'bandeau-telephone',
		viewport: PHONE,
		isCapture: false,
		isSaved: false,
		act: (page) => page.locator('.strip-toggle').click(),
	},
];

async function capture(browser, origin, state) {
	const { name, act, isSaved = true } = state;
	const { page, context, problems } = await openState(browser, origin, state);
	try {
		await act?.(page);
		await settle(page);
		if (isSaved) {
			await page.screenshot({
				path: join(CAPTURE_FOLDER, `inventaire-${name}.jpg`),
				type: 'jpeg',
				quality: JPEG_QUALITY,
			});
		}
		problems.push(...(await defectsOf(page)));
	} catch (error) {
		problems.push(String(error));
	}
	await context.close();
	console.log(`${problems.length === 0 ? 'ok  ' : 'FAIL'} ${name}`);
	return problems.map((problem) => `${name}: ${problem}`);
}

const { server, origin } = await startServer();
const browser = await chromium.launch();
await mkdir(CAPTURE_FOLDER, { recursive: true });
const failures = [];
for (const state of CAPTURES) {
	// oxlint-disable-next-line no-await-in-loop -- one page at a time
	failures.push(...(await capture(browser, origin, state)));
}
await browser.close();
server.close();
if (failures.length > 0) {
	console.error(failures.join('\n'));
	process.exitCode = 1;
}
