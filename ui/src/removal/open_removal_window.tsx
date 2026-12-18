import { t } from '@lingui/core/macro';
import { Modal } from '@minimalstuff/ui';

import type { Instance } from '#instances/types.ts';
import { RemovalWindow } from '#removal/removal_window.tsx';

type RemovalRequest = {
	instance: Instance;
	machine: string;
	/** Selects the control the focus goes back to, when it is still there. */
	openerSelector: string;
};

export function openRemovalWindow({
	instance,
	machine,
	openerSelector,
}: Readonly<RemovalRequest>): void {
	const returnFocusRef = {
		get current() {
			return document.querySelector<HTMLElement>(openerSelector);
		},
	};
	const { name } = instance;
	void Modal.call({
		'aria-label': t`Remove the worktree ${name}?`,
		size: 'md',
		returnFocusRef,
		children: (close) => (
			<RemovalWindow instance={instance} machine={machine} close={close} />
		),
	});
}
