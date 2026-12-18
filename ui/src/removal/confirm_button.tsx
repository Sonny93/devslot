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
	const label = isRemoving
		? `Suppression de ${name} en cours`
		: `Supprimer ${name}`;

	return (
		<button
			type="button"
			className="button button-danger-solid"
			aria-disabled={isDisabled || undefined}
			aria-describedby={noteId}
			aria-label={label}
			onClick={onConfirm}
		>
			{isRemoving ? 'Suppression…' : 'Supprimer'}
		</button>
	);
}
