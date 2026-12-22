import type { Checkout, CheckoutKind } from '#ui/visual/mockup/inventory.ts';
import { type Texts, countText } from '#ui/visual/mockup/texts.ts';

const KINDS: readonly CheckoutKind[] = [
	'worktree',
	'clone',
	'leftover',
	'broken_link',
];

/** « 1 clone, 2 restes »: how many folders of each kind. */
export function kindCountsText(
	texts: Texts,
	folders: readonly Checkout[]
): string {
	return KINDS.flatMap((kind) => {
		const { length } = folders.filter((folder) => folder.kind === kind);
		return length > 0
			? [countText(texts, texts.folderKinds[kind], length)]
			: [];
	}).join(', ');
}
