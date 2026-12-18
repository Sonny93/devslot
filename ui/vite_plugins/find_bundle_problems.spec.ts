import { describe, expect, it } from 'vitest';

import { findBundleProblems } from '#ui/vite_plugins/find_bundle_problems.ts';

const NOTICES = 'notices.md';
const FILES = ['index.html', 'assets/app.js', 'assets/app.css', NOTICES];
const PAGE = '<script type="module" src="/assets/app.js"></script>';

describe('findBundleProblems', () => {
	it('should find nothing in the files ds serves', () => {
		const problems = findBundleProblems({
			fileNames: FILES,
			page: PAGE,
			noticesFileName: NOTICES,
		});

		expect(problems).toEqual([]);
	});

	it('should report an extra file and a missing one', () => {
		const problems = findBundleProblems({
			fileNames: ['index.html', 'assets/app.js', 'assets/font.woff2', NOTICES],
			page: PAGE,
			noticesFileName: NOTICES,
		});

		expect(problems).toEqual([
			'ds has no route for assets/font.woff2',
			'the build did not emit assets/app.css',
		]);
	});

	it.each([
		['<link href="https://example.com/a.css">', 'names another origin'],
		['<style>body {}</style>', 'carries an inline style'],
		['<p style="color: red">', 'carries an inline style'],
		['<script>run()</script>', 'carries an inline script'],
		['<body onload="run()">', 'carries an inline handler'],
	])('should report a page holding %s', (page, problem) => {
		const problems = findBundleProblems({
			fileNames: FILES,
			page,
			noticesFileName: NOTICES,
		});

		expect(problems).toEqual([`index.html ${problem}`]);
	});
});
