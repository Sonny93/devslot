import { Trans, useLingui } from '@lingui/react/macro';

import { useInstanceControls } from '#actions/use_instance_controls.ts';
import {
	isFolderMissing,
	projectLabel,
	projectOf,
} from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';
import { BrokenLinkNote } from '#projects/broken_link_note.tsx';
import { checkoutOfInstance } from '#projects/inventory.ts';
import { openRemovalWindow } from '#removal/open_removal_window.tsx';
import { subjectOfInstance } from '#removal/removal_subject.ts';
import { Icon } from '#shell/icons.tsx';

function RemoveButton({ instance }: Readonly<{ instance: Instance }>) {
	const { blockedBy } = useInstanceControls(instance.name);
	const { snapshot } = usePage();

	const open = () => {
		if (blockedBy !== null) return;
		openRemovalWindow({
			subject: subjectOfInstance(instance),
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
				{instance.worktree ? (
					<Trans>Remove the worktree…</Trans>
				) : (
					<Trans>Remove the instance…</Trans>
				)}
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
	const { snapshot } = usePage();
	const checkout = checkoutOfInstance(snapshot.listing, instance.name);
	const project = projectLabel(projectOf(instance));
	const isRemovable = instance.worktree === true || isFolderMissing(instance);
	if (checkout?.kind === 'broken_link' && !isFolderMissing(instance)) {
		return <BrokenLinkNote checkout={checkout} name={instance.name} />;
	}
	if (!isRemovable && instance.worktree === null) {
		return null;
	}
	return (
		<div className="remove-section">
			{isRemovable ? (
				<RemoveButton instance={instance} />
			) : (
				<p className="muted-small">
					{t`Main checkout of ${project}: it cannot be removed from here.`}
				</p>
			)}
		</div>
	);
}
