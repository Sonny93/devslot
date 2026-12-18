/**
 * Measures of the common visual criterion (M1 to M4, M7). Each one returns a
 * line per defect, naming the element: an empty list means the page passes.
 */

/** Words that may be cut over two lines: the closed list of the criterion. */
const BREAKABLE_WORDS = [
	'path',
	'branch',
	'instance-title',
	'log',
	'database',
	'port-target',
];
const BREAKABLE_SELECTOR = BREAKABLE_WORDS.map(
	(kind) => `[data-may-break="${kind}"]`
).join(', ');
/* A control with a second text says which part stays on one line. */
const SINGLE_LINE_SELECTOR =
	':is(h1, th, button, [role="menuitem"]):not(:has([data-single-line])), [data-single-line]';
/* The toaster of the library is wider than itself on purpose, a negative
   margin leaving room for the focus outline. Its content is still checked. */
const BLEEDING_SELECTOR = '.ms-toaster';
const TARGET_SELECTOR =
	'button, a[href], input, select, [role="button"], [role="menuitem"]';
const MINIMUM_TARGET_PIXELS = 24;
const ROUNDING_PIXELS = 1;

function describeElement(element: Element): string {
	const classes = [...element.classList].slice(0, 3).join('.');
	const text = (element.textContent ?? '').trim().slice(0, 40);
	return `<${element.localName}${classes && `.${classes}`}> "${text}"`;
}

function isRendered(element: Element): boolean {
	const isHiddenOnPurpose = element.closest(
		'.visually-hidden, .sr-only, .ms-sr-only, svg'
	);
	return !isHiddenOnPurpose && element.checkVisibility();
}

function elementsOf(root: Element, selector = '*'): HTMLElement[] {
	return [...root.querySelectorAll<HTMLElement>(selector)].filter(isRendered);
}

/** M1: no horizontal scroll outside the declared scroll containers. */
export function pageOverflows(root: Element): string[] {
	const page = root.ownerDocument.documentElement;
	const scrolled = elementsOf(root)
		.filter((element) => !element.hasAttribute('data-scroll-container'))
		.filter((element) =>
			['auto', 'scroll'].includes(getComputedStyle(element).overflowX)
		)
		.filter(
			(element) => element.scrollWidth > element.clientWidth + ROUNDING_PIXELS
		)
		.map((element) => `undeclared scroll in ${describeElement(element)}`);
	return page.scrollWidth > page.clientWidth
		? [`page is ${page.scrollWidth - page.clientWidth}px too wide`, ...scrolled]
		: scrolled;
}

function silentOverflowOf(element: HTMLElement): string | null {
	const isTooWide =
		element.clientWidth > 0 &&
		element.scrollWidth > element.clientWidth + ROUNDING_PIXELS;
	const style = getComputedStyle(element);
	if (!isTooWide || ['auto', 'scroll'].includes(style.overflowX)) {
		return null;
	}
	if (style.textOverflow !== 'ellipsis' || style.overflowX === 'visible') {
		return `silent overflow of ${describeElement(element)}`;
	}
	return element.title === (element.textContent ?? '').trim()
		? null
		: `truncated without its full text as title: ${describeElement(element)}`;
}

/** M2: no text runs out or is clipped without saying so. */
export function silentOverflows(root: Element): string[] {
	return elementsOf(root)
		.filter((element) => !element.matches(BLEEDING_SELECTOR))
		.filter((element) => (element.textContent ?? '').trim() !== '')
		.map(silentOverflowOf)
		.filter((defect) => defect !== null);
}

function wordsOf(textNode: Text) {
	return [...textNode.data.matchAll(/\S+/g)].map((match) => {
		const range = textNode.ownerDocument.createRange();
		range.setStart(textNode, match.index);
		range.setEnd(textNode, match.index + match[0].length);
		return { word: match[0], range };
	});
}

function textNodesOf(root: Element): Text[] {
	const walker = root.ownerDocument.createTreeWalker(
		root,
		NodeFilter.SHOW_TEXT
	);
	const textNodes: Text[] = [];
	while (walker.nextNode()) {
		const textNode = walker.currentNode as Text;
		const parent = textNode.parentElement;
		if (parent && textNode.data.trim() !== '' && isRendered(parent)) {
			textNodes.push(textNode);
		}
	}
	return textNodes;
}

/** Rectangles that do not overlap vertically are on different lines. */
function lineCount(rectangles: readonly DOMRect[]): number {
	let lines = 0;
	let lineBottom = Number.NEGATIVE_INFINITY;
	const sorted = [...rectangles]
		.filter((rectangle) => rectangle.width > 0)
		.toSorted((first, second) => first.top - second.top);
	for (const rectangle of sorted) {
		if (rectangle.top >= lineBottom - ROUNDING_PIXELS) {
			lines += 1;
			lineBottom = rectangle.bottom;
		}
	}
	return lines;
}

/** M3: no word is cut over two lines, outside the closed list. */
export function cutWords(root: Element): string[] {
	return textNodesOf(root)
		.filter((textNode) => !textNode.parentElement?.closest(BREAKABLE_SELECTOR))
		.flatMap(wordsOf)
		.filter(({ range }) => lineCount([...range.getClientRects()]) > 1)
		.map(({ word }) => `word cut over two lines: "${word}"`);
}

/** M4: titles, headers, buttons and labels stay on one line. */
export function wrappedLines(root: Element): string[] {
	return elementsOf(root, SINGLE_LINE_SELECTOR)
		.filter((element) => {
			const rectangles = textNodesOf(element).flatMap((textNode) => {
				const range = textNode.ownerDocument.createRange();
				range.selectNodeContents(textNode);
				return [...range.getClientRects()];
			});
			return lineCount(rectangles) > 1;
		})
		.map((element) => `wraps: ${describeElement(element)}`);
}

/** M7: buttons, links and fields are at least 24 by 24 pixels. */
export function smallTargets(root: Element): string[] {
	return elementsOf(root, TARGET_SELECTOR).flatMap((element) => {
		const { width, height } = element.getBoundingClientRect();
		const isLargeEnough =
			width >= MINIMUM_TARGET_PIXELS && height >= MINIMUM_TARGET_PIXELS;
		return isLargeEnough
			? []
			: [
					`target of ${Math.round(width)}x${Math.round(height)}: ${describeElement(element)}`,
				];
	});
}

export function layoutDefects(root: Element): string[] {
	return [
		...pageOverflows(root),
		...silentOverflows(root),
		...cutWords(root),
		...wrappedLines(root),
		...smallTargets(root),
	];
}
