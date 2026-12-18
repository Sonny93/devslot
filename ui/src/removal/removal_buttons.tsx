import { useEffect, useRef } from 'react';

import { ConfirmButton } from '#removal/confirm_button.tsx';
import {
	type BlockedBy,
	type RemovalStage,
	blockNoteOf,
	isConfirmable,
	isRefusal,
} from '#removal/removal_stage.ts';

const BLOCK_NOTE_ID = 'removal-block-note';

type RemovalButtonsProps = {
	name: string;
	stage: RemovalStage;
	blockedBy: BlockedBy;
	onConfirm: () => void;
	onReadAgain: () => void;
	onClose: () => void;
};

export function RemovalButtons({
	name,
	stage,
	blockedBy,
	onConfirm,
	onReadAgain,
	onClose,
}: Readonly<RemovalButtonsProps>) {
	const closeRef = useRef<HTMLButtonElement>(null);
	const note = blockNoteOf(stage, blockedBy);
	const isRemoving = stage.id === 'removing';
	const isCancel = stage.id === 'ready' && isConfirmable(stage);
	const closeClassName = isRefusal(stage) ? 'button button-primary' : 'button';

	/* The button that held the focus may be gone with its stage. */
	useEffect(() => {
		if (document.activeElement === document.body) closeRef.current?.focus();
	}, [stage.id]);

	return (
		<div className="removal-footer">
			{note && (
				<p className="muted-small removal-note" id={BLOCK_NOTE_ID}>
					{note}
				</p>
			)}
			<button
				ref={closeRef}
				type="button"
				className={closeClassName}
				onClick={onClose}
			>
				{isCancel ? 'Annuler' : 'Fermer'}
			</button>
			{isConfirmable(stage) && (
				<ConfirmButton
					name={name}
					isRemoving={isRemoving}
					isDisabled={isRemoving || blockedBy !== null}
					noteId={note ? BLOCK_NOTE_ID : undefined}
					onConfirm={onConfirm}
				/>
			)}
			{stage.id === 'error' && (
				<button type="button" className="button" onClick={onReadAgain}>
					Relire l'aperçu
				</button>
			)}
		</div>
	);
}
