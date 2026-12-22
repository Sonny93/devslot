import { i18n } from '@lingui/core';
import { I18nProvider } from '@lingui/react';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';

import { buildInstance } from '#instances/instance_factory.ts';
import { RemovalHeading } from '#removal/removal_heading.tsx';
import { subjectOfInstance } from '#removal/removal_subject.ts';

function renderHeading(branch: string): string {
	const heading = createElement(RemovalHeading, {
		subject: subjectOfInstance(buildInstance({ branch })),
		machine: 'bmax',
	});
	return renderToStaticMarkup(createElement(I18nProvider, { i18n }, heading));
}

describe('removal heading', () => {
	it.each([
		['feat/a<b>x</b>', 'feat/a&lt;b&gt;x&lt;/b&gt;'],
		['x<1/>y', 'x&lt;1/&gt;y'],
		['main<0></0>', 'main&lt;0&gt;&lt;/0&gt;'],
	])('should show the branch %s with its tags', (branch, escaped) => {
		expect(renderHeading(branch)).toContain(`>${escaped}</span>`);
	});
});
