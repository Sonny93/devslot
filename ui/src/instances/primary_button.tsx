import { primaryActionOf } from '#actions/availability.ts';
import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { OpenLink } from '#instances/open_link.tsx';
import type { Instance } from '#instances/types.ts';
import { useKeepFocus } from '#page/use_keep_focus.ts';

/** The main action of an instance, the same in its row and in its panel. */
export function PrimaryButton({ instance }: Readonly<{ instance: Instance }>) {
	const { blockedBy, run } = useInstanceControls(instance.name);
	const keepFocus = useKeepFocus();
	const primary = primaryActionOf(instance);
	if (primary.kind === 'none') {
		return null;
	}
	if (primary.kind === 'open') {
		return (
			<OpenLink
				name={instance.name}
				target={primary.target}
				linkRef={keepFocus}
			/>
		);
	}
	const isOff = primary.kind === 'waiting' || blockedBy !== null;
	const handleClick = () => {
		if (!isOff && primary.kind === 'action') run(primary.id);
	};

	return (
		<button
			ref={keepFocus}
			type="button"
			className="button"
			aria-disabled={isOff || undefined}
			onClick={handleClick}
		>
			{primary.label}
			<span className="visually-hidden"> {instance.name}</span>
		</button>
	);
}
