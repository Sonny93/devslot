import { t } from '@lingui/core/macro';
import { toast } from '@minimalstuff/ui';

import { hasHiddenCharacter } from '#projects/shell_path.ts';
import { shellWord } from '#removal/sentences.ts';

/** Instance names hold no colon: this id is never one of their toasts. */
const COPY_TOAST_ID = 'devslot:copy';

/**
 * The path as a shell word, for the terminal it is pasted in. A folder name
 * comes from the disk: one that would hide what is pasted is not copied.
 */
export function copyPath(path: string) {
	const options = { id: COPY_TOAST_ID };
	if (hasHiddenCharacter(path)) {
		toast.error(t`Not copied: the path holds hidden characters`, options);
		return;
	}
	void navigator.clipboard
		.writeText(shellWord(path))
		.then(() => toast.success(t`Path copied`, options), reportCopyFailure);
}

export function reportCopyFailure() {
	toast.error(t`Could not copy`, { id: COPY_TOAST_ID });
}
