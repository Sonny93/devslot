import { useLingui } from '@lingui/react/macro';

type ConfirmButtonProps = {
	name: string;
	isRemoving: boolean;
	isDisabled: boolean;
	noteId: string | undefined;
	onConfirm: () => void;
};

export function ConfirmButton({
	name,
	isRemoving,
	isDisabled,
	noteId,
	onConfirm,
}: Readonly<ConfirmButtonProps>) {
	const { t } = useLingui();
	const label = isRemoving ? t`Removing ${name}` : t`Remove ${name}`;

	return (
		<button
			type="button"
			className="button button-danger-solid"
			aria-disabled={isDisabled || undefined}
			aria-describedby={noteId}
			aria-label={label}
			onClick={onConfirm}
		>
			{isRemoving ? t`Removing…` : t`Remove`}
		</button>
	);
}
