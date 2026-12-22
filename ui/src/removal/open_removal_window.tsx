import { i18n } from '@lingui/core';
import { t } from '@lingui/core/macro';
import { Modal } from '@minimalstuff/ui';

import type { RemovalSubject } from '#removal/removal_subject.ts';
import { RemovalWindow } from '#removal/removal_window.tsx';

type RemovalRequest = {
	subject: RemovalSubject;
	machine: string;
	/** Selects the control the focus goes back to, when it is still there. */
	openerSelector: string;
};

function titleOf({ kind, name }: Readonly<RemovalSubject>): string {
	switch (kind) {
		case 'worktree':
			return t`Remove the worktree ${name}?`;
		case 'leftover':
			return t`Remove the leftover ${name}?`;
		case 'instance':
			return t`Remove the instance ${name}?`;
	}
}

export function openRemovalWindow({
	subject,
	machine,
	openerSelector,
}: Readonly<RemovalRequest>): void {
	const returnFocusRef = {
		get current() {
			return (
				document.querySelector<HTMLElement>(openerSelector) ??
				document.querySelector<HTMLElement>('main')
			);
		},
	};
	const opened = Modal.call({
		'aria-label': titleOf(subject),
		size: 'md',
		returnFocusRef,
		children: (close) => (
			<RemovalWindow subject={subject} machine={machine} close={close} />
		),
	});
	const stopRenaming = i18n.on('change', () => {
		Modal.update(opened, { 'aria-label': titleOf(subject) });
	});
	void opened.finally(stopRenaming);
}
