import { useLingui } from '@lingui/react';
import { ModalFooter } from '@minimalstuff/ui';

import { RemovalBody } from '#removal/removal_body.tsx';
import { RemovalButtons } from '#removal/removal_buttons.tsx';
import { RemovalHeading } from '#removal/removal_heading.tsx';
import { statusOf } from '#removal/removal_stage.ts';
import type { RemovalSubject } from '#removal/removal_subject.ts';
import { useLateMessage } from '#removal/use_late_message.ts';
import { useRemoval } from '#removal/use_removal.ts';

type RemovalWindowProps = {
	subject: RemovalSubject;
	machine: string;
	close: () => void;
};

/** The preview of a removal, then the removal itself. It never forces. */
export function RemovalWindow({
	subject,
	machine,
	close,
}: Readonly<RemovalWindowProps>) {
	/* The modal is drawn from a store: it subscribes to the language itself. */
	useLingui();
	const { name } = subject;
	const { stage, blockedBy, confirm, readAgain } = useRemoval(subject, close);
	const status = useLateMessage(statusOf(name, stage, blockedBy));

	return (
		<div className="removal">
			<RemovalHeading subject={subject} machine={machine} />
			<RemovalBody stage={stage} subject={subject} />
			<output className="visually-hidden">{status}</output>
			<ModalFooter>
				<RemovalButtons
					name={name}
					stage={stage}
					blockedBy={blockedBy}
					onConfirm={confirm}
					onReadAgain={readAgain}
					onClose={close}
				/>
			</ModalFooter>
		</div>
	);
}
