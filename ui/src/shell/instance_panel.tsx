import { SidePanel } from '@minimalstuff/ui';
import type { RefObject } from 'react';

import { projectOf } from '#instances/instances.ts';
import { PanelContent } from '#instances/panel/panel_content.tsx';
import type { Instance } from '#instances/types.ts';

type PanelProps = {
	instance: Instance;
	isOpen: boolean;
	/** Said here when the panel hides the banner that says it. */
	hiddenFailure: string;
	/** Where focus goes on close when nothing opened the panel. */
	returnFocusRef: RefObject<HTMLElement | null> | undefined;
	/** Beside the list on wide screens, over it below. */
	isOverlay: boolean;
	/** `false` for the instance already selected when the page loaded. */
	takesFocus: boolean;
	onClose: () => void;
};

export function InstancePanel({
	instance,
	isOpen,
	hiddenFailure,
	returnFocusRef,
	isOverlay,
	takesFocus,
	onClose,
}: Readonly<PanelProps>) {
	const relation =
		instance.worktree === false ? 'Checkout principal de' : 'Worktree de';

	return (
		<SidePanel
			isOpen={isOpen}
			returnFocusRef={returnFocusRef}
			focusOnOpen={takesFocus}
			panelClassName="instance-panel"
			size="sm"
			overlayBelow={isOverlay ? 'xl' : 'never'}
			title={
				<span className="panel-title" data-may-break="instance-title">
					{instance.name}
				</span>
			}
			collapseLabel="Fermer le panneau"
			collapseIcon="ms-icon-close"
			onClose={onClose}
		>
			<output className="panel-failure">{hiddenFailure}</output>
			<p className="muted-small">
				{relation} {projectOf(instance)}
			</p>
			<PanelContent instance={instance} isOpen={isOpen} />
		</SidePanel>
	);
}
