import { SidePanel } from '@minimalstuff/ui';

import { projectOf } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';

type PanelProps = {
	instance: Instance;
	/** Beside the list on wide screens, over it below. */
	isOverlay: boolean;
	/** `false` for the instance already selected when the page loaded. */
	takesFocus: boolean;
	onClose: () => void;
};

export function InstancePanel({
	instance,
	isOverlay,
	takesFocus,
	onClose,
}: Readonly<PanelProps>) {
	const relation =
		instance.worktree === false ? 'Checkout principal de' : 'Worktree de';

	return (
		<SidePanel
			isOpen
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
			<p className="muted-small">
				{relation} {projectOf(instance)}
			</p>
		</SidePanel>
	);
}
