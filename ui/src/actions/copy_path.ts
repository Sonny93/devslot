import { t } from '@lingui/core/macro';
import { toast } from '@minimalstuff/ui';

/** Instance names hold no colon: this id is never one of their toasts. */
const COPY_TOAST_ID = 'devslot:copy';

export function copyPath(path: string) {
	const options = { id: COPY_TOAST_ID };
	void navigator.clipboard
		.writeText(path)
		.then(() => toast.success(t`Path copied`, options), reportCopyFailure);
}

export function reportCopyFailure() {
	toast.error(t`Could not copy`, { id: COPY_TOAST_ID });
}
