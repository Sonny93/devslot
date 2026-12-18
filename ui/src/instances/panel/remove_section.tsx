import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { projectOf } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { Icon } from '#shell/icons.tsx';

function RemoveButton({ name }: Readonly<{ name: string }>) {
	const { blockedBy } = useInstanceControls(name);

	return (
		<>
			{/* The removal dialog is not built yet. */}
			<button
				type="button"
				className="button button-danger"
				aria-disabled={blockedBy !== null || undefined}
				data-single-line=""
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
				<RemoveButton name={instance.name} />
			) : (
				<p className="muted-small">
					Checkout principal de {projectOf(instance)} : il ne se supprime pas
					d'ici.
				</p>
			)}
		</div>
	);
}
