import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { projectOf } from '#instances/instances.ts';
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
				Supprimer le worktree…
			</button>
			<p className="muted-small">
				devslot montre d'abord ce qui serait perdu. L'interface ne force jamais.
			</p>
		</>
	);
}

export function RemoveSection({ instance }: Readonly<{ instance: Instance }>) {
	if (instance.worktree === null) {
		return null;
	}
	return (
		<div className="remove-section">
			{instance.worktree ? (
				<RemoveButton instance={instance} />
			) : (
				<p className="muted-small">
					Checkout principal de {projectOf(instance)} : il ne se supprime pas
					d'ici.
				</p>
			)}
		</div>
	);
}
