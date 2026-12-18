/** The files `ds` embeds and serves, besides the license notices. */
const SERVED_FILES = ['index.html', 'assets/app.js', 'assets/app.css'];

const PAGE_FILE = 'index.html';

const FORBIDDEN_IN_PAGE = [
	{ pattern: /https?:\/\//i, problem: 'names another origin' },
	{ pattern: /<style|\sstyle=/i, problem: 'carries an inline style' },
	{ pattern: /<script(?![^>]*\ssrc=)/i, problem: 'carries an inline script' },
	{ pattern: /\son[a-z]+=|javascript:/i, problem: 'carries an inline handler' },
];

type BundleDescription = {
	fileNames: string[];
	page: string;
	noticesFileName: string;
};

/**
 * What would make the built interface unusable once embedded: a file the
 * server has no route for, a missing file, or a page the server's content
 * security policy refuses.
 */
export function findBundleProblems({
	fileNames,
	page,
	noticesFileName,
}: Readonly<BundleDescription>): string[] {
	const expected = [...SERVED_FILES, noticesFileName];
	const unexpected = fileNames
		.filter((fileName) => !expected.includes(fileName))
		.map((fileName) => `ds has no route for ${fileName}`);
	const missing = expected
		.filter((fileName) => !fileNames.includes(fileName))
		.map((fileName) => `the build did not emit ${fileName}`);
	const refused = FORBIDDEN_IN_PAGE.filter(({ pattern }) =>
		pattern.test(page)
	).map(({ problem }) => `${PAGE_FILE} ${problem}`);

	return [...unexpected, ...missing, ...refused];
}
