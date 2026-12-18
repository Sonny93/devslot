import type { Plugin } from 'vite';

import { findBundleProblems } from '#ui/vite_plugins/find_bundle_problems.ts';

/** Fails the build when its output is not what `ds` can embed and serve. */
export function servedBundle(noticesFileName: string): Plugin {
	return {
		name: 'devslot:served-bundle',
		apply: 'build',
		enforce: 'post',
		generateBundle: {
			// After Vite has emitted the page and the license notices.
			order: 'post',
			handler(_options, bundle) {
				const page = bundle['index.html'];
				const problems = findBundleProblems({
					fileNames: Object.keys(bundle),
					page: page?.type === 'asset' ? String(page.source) : '',
					noticesFileName,
				});
				if (problems.length > 0) this.error(problems.join('\n'));
			},
		},
	};
}
