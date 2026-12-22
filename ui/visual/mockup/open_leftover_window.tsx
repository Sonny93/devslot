import { i18n } from '@lingui/core';
import { Modal } from '@minimalstuff/ui';

import { type Checkout, folderNameOf } from '#ui/visual/mockup/inventory.ts';
import { LeftoverWindow } from '#ui/visual/mockup/leftover_window.tsx';
import { textsOf } from '#ui/visual/mockup/texts.ts';

type LeftoverRequest = {
	checkout: Checkout;
	project: string;
	machine: string;
};

export function openLeftoverWindow({
	checkout,
	project,
	machine,
}: Readonly<LeftoverRequest>): void {
	const returnFocusRef = {
		get current() {
			return (
				document.querySelector<HTMLElement>(
					`[data-leftover="${checkout.id}"]`
				) ?? document.querySelector<HTMLElement>('main')
			);
		},
	};
	const titleOf = () =>
		textsOf(i18n.locale).leftoverTitle(folderNameOf(checkout.path));
	const opened = Modal.call({
		'aria-label': titleOf(),
		size: 'md',
		returnFocusRef,
		children: (close) => (
			<LeftoverWindow
				checkout={checkout}
				project={project}
				machine={machine}
				close={close}
			/>
		),
	});
	const stopRenaming = i18n.on('change', () => {
		Modal.update(opened, { 'aria-label': titleOf() });
	});
	void opened.finally(stopRenaming);
}
