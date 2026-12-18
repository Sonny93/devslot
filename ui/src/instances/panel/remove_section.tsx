import { Trans, useLingui } from '@lingui/react/macro';

import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { projectLabel, projectOf } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';
import { openRemovalWindow } from '#removal/open_removal_window.tsx';
import { Icon } from '#shell/icons.tsx';

function RemoveButton({ instance }: Readonly<{ instance: Instance }>) {
	const { blockedBy } = useInstanceControls(instance.name);
	const { snapshot } = usePage();

	const open = () => {
		if (blockedBy !== null) return;
		openRemovalWindow({
			instance,
			machine: snapshot.machine,
			openerSelector: '[data-remove-button]',
		});
	};

	return (
		<>
			<button
				type="button"
				className="button button-danger"
				aria-disabled={blockedBy !== null || undefined}
				data-single-line=""
				data-remove-button=""
				onClick={open}
			>
				<Icon name="trash" />
				<Trans>Remove the worktree…</Trans>
			</button>
			<p className="muted-small">
				<Trans>
					devslot first shows what would be lost. The interface never forces.
				</Trans>
			</p>
		</>
	);
}

export function RemoveSection({ instance }: Readonly<{ instance: Instance }>) {
	const { t } = useLingui();
	const project = projectLabel(projectOf(instance));
	if (instance.worktree === null) {
		return null;
	}
	return (
		<div className="remove-section">
			{instance.worktree ? (
				<RemoveButton instance={instance} />
			) : (
				<p className="muted-small">
					{t`Main checkout of ${project}: it cannot be removed from here.`}
				</p>
			)}
		</div>
	);
}
