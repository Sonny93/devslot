import { afterEach, describe, expect, it } from 'vitest';
import { page } from 'vitest/browser';

import {
	cutWords,
	pageOverflows,
	silentOverflows,
	smallTargets,
	wrappedLines,
} from '#ui/visual/layout_checks.ts';

function mount(markup: string): HTMLElement {
	const container = document.createElement('div');
	// oxlint-disable-next-line no-restricted-properties -- fixed markup of the test
	container.innerHTML = markup;
	document.body.append(container);
	return container;
}

afterEach(() => document.body.replaceChildren());

describe('the two defects of the previous interface', () => {
	it('should detect a port table cutting a word at 1100px', async () => {
		await page.viewport(1100, 800);
		const container = mount(`
			<table style="table-layout:fixed;width:180px">
				<tr><td style="width:60px;overflow-wrap:anywhere">VITE_HMR_PORT</td><td>20051</td></tr>
			</table>`);

		expect(cutWords(container)).toEqual([
			'word cut over two lines: "VITE_HMR_PORT"',
		]);
	});

	it('should detect a title wrapping at 500px', async () => {
		await page.viewport(500, 800);
		const container = mount(
			'<h1 style="width:200px;font-size:22px">my-links-fix-search accents 9c41</h1>'
		);

		expect(wrappedLines(container)).toHaveLength(1);
	});
});

describe('the other measures', () => {
	it('should accept a path cut over two lines only when declared', () => {
		const style = 'width:60px;overflow-wrap:anywhere';
		const path = '/home/sonny/dev/.worktrees/my-links';

		const container = mount(
			`<p data-may-break="path" style="${style}">${path}</p>`
		);

		expect(cutWords(container)).toEqual([]);
	});

	it('should detect a page wider than the screen', () => {
		const container = mount('<div style="width:3000px">wide</div>');

		expect(pageOverflows(container)).toHaveLength(1);
	});

	it.each([
		['running out', 'white-space:nowrap', ''],
		['clipped', 'white-space:nowrap;overflow:hidden', ''],
		[
			'truncated without a title',
			'white-space:nowrap;overflow:hidden;text-overflow:ellipsis',
			'',
		],
	])('should detect a text %s', (_case, style, attributes) => {
		const container = mount(
			`<p style="width:40px;${style}" ${attributes}>a very long sentence</p>`
		);

		expect(silentOverflows(container)).toHaveLength(1);
	});

	it('should accept a truncated text with its full text as title', () => {
		const style =
			'width:40px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis';

		const container = mount(
			`<p style="${style}" title="a very long sentence">a very long sentence</p>`
		);

		expect(silentOverflows(container)).toEqual([]);
	});

	it('should detect a target under 24 pixels', () => {
		const container = mount(
			'<button style="width:16px;height:16px;padding:0">x</button>'
		);

		expect(smallTargets(container)).toHaveLength(1);
	});
});
