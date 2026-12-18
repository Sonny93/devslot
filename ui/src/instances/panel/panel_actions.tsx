import { canRun } from '#actions/availability.ts';
import { ACTIONS } from '#actions/definitions.ts';
import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { PrimaryButton } from '#instances/primary_button.tsx';
import type { Instance } from '#instances/types.ts';
import { useKeepFocus } from '#page/use_keep_focus.ts';

function AppButton({
	instance,
	actionId,
}: Readonly<{ instance: Instance; actionId: 'restart' | 'stop' }>) {
	const { blockedBy, run } = useInstanceControls(instance.name);
	const keepFocus = useKeepFocus();
	const isOff = blockedBy !== null || !canRun(instance, actionId);
	const handleClick = () => {
		if (!isOff) run(actionId);
	};

	return (
		<button
			ref={keepFocus}
			type="button"
			className="button"
			aria-disabled={isOff || undefined}
			data-single-line=""
			onClick={handleClick}
		>
			{actionId === 'restart' ? 'Redémarrer' : ACTIONS.stop.menu}
		</button>
	);
}

/**
 * The buttons stay when the state does not let them run, so the focus never
 * falls. A failed app has « Redémarrer » as its main button already.
 */
export function PanelActions({ instance }: Readonly<{ instance: Instance }>) {
	const hasApp = instance.app !== undefined;
	const isFailed = instance.app?.state === 'failed';

	return (
		<div className="panel-actions">
			<PrimaryButton instance={instance} />
			{hasApp && !isFailed && (
				<AppButton instance={instance} actionId="restart" />
			)}
			{hasApp && <AppButton instance={instance} actionId="stop" />}
		</div>
	);
}
