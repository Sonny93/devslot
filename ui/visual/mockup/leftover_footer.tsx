import { useTexts } from '#ui/visual/mockup/texts.ts';

type LeftoverFooterProps = {
	isRemovable: boolean;
	isRemoving: boolean;
	onClose: () => void;
	onConfirm: () => void;
};

export function LeftoverFooter({
	isRemovable,
	isRemoving,
	onClose,
	onConfirm,
}: Readonly<LeftoverFooterProps>) {
	const texts = useTexts();

	if (!isRemovable) {
		return (
			<div className="removal-footer">
				<button
					type="button"
					className="button button-primary"
					onClick={onClose}
				>
					{texts.close}
				</button>
			</div>
		);
	}
	return (
		<div className="removal-footer">
			<button type="button" className="button" onClick={onClose}>
				{texts.cancel}
			</button>
			<button
				type="button"
				className="button button-danger-solid"
				aria-disabled={isRemoving || undefined}
				onClick={onConfirm}
			>
				{isRemoving ? texts.removing : texts.remove}
			</button>
		</div>
	);
}
