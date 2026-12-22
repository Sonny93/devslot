import { t } from '@lingui/core/macro';
import { toast } from '@minimalstuff/ui';

import { lastLineOf, type Outcome } from '#actions/outcome.ts';

const NON_BREAKING_HYPHEN = '\u2011';

/** A browser cuts a name at its hyphens: the title of a toast keeps it whole. */
function titleOf(message: string, name: string): string {
	return message.replace(name, name.replaceAll('-', NON_BREAKING_HYPHEN));
}

/**
 * One toast per instance: a new result replaces the previous one. Only a
 * success closes on its own. Without `showDetail`, a failure offers no detail.
 */
export function toastOutcome(
	name: string,
	{ kind, message, hint, output }: Outcome,
	showDetail?: () => void
) {
	const options = { id: name };
	const title = titleOf(message, name);
	if (kind === 'success') {
		toast.success(title, options);
		return;
	}
	if (kind !== 'failure') {
		toast.warning(title, { ...options, description: hint });
		return;
	}
	toast.error(title, {
		...options,
		description: lastLineOf(output) || undefined,
		action: showDetail && { label: t`View details`, onClick: showDetail },
	});
}
