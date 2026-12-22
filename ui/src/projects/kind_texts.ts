import { type MessageDescriptor, i18n } from '@lingui/core';
import { msg, plural } from '@lingui/core/macro';

import { KIND_ORDER } from '#projects/groups.ts';
import type { Checkout, CheckoutKind } from '#projects/types.ts';

const KIND_TAGS: Record<CheckoutKind, MessageDescriptor> = {
	worktree: msg`unregistered`,
	clone: msg`clone`,
	leftover: msg`leftover`,
	broken_link: msg`broken link`,
};

function kindCountText(kind: CheckoutKind, count: number): string {
	switch (kind) {
		case 'worktree':
			return plural(count, {
				one: '# unregistered worktree',
				other: '# unregistered worktrees',
			});
		case 'clone':
			return plural(count, { one: '# clone', other: '# clones' });
		case 'leftover':
			return plural(count, { one: '# leftover', other: '# leftovers' });
		case 'broken_link':
			return plural(count, { one: '# broken link', other: '# broken links' });
	}
}

/** "1 clone, 2 leftovers": how many folders of each kind. */
export function kindCountsText(folders: readonly Checkout[]): string {
	return KIND_ORDER.flatMap((kind) => {
		const { length } = folders.filter((folder) => folder.kind === kind);
		return length > 0 ? [kindCountText(kind, length)] : [];
	}).join(', ');
}

export function kindTagText(kind: CheckoutKind): string {
	return i18n._(KIND_TAGS[kind]);
}
