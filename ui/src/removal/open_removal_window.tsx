import { i18n } from '@lingui/core';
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
	const { name, worktree } = instance;
	const titleOf = () =>
		worktree === true
			? t`Remove the worktree ${name}?`
			: t`Remove the instance ${name}?`;
	const opened = Modal.call({
		'aria-label': titleOf(),
		size: 'md',
		returnFocusRef,
		children: (close) => (
			<RemovalWindow instance={instance} machine={machine} close={close} />
		),
	});
	const stopRenaming = i18n.on('change', () => {
		Modal.update(opened, { 'aria-label': titleOf() });
	});
	void opened.finally(stopRenaming);
}
