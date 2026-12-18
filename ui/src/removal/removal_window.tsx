import { useLingui } from '@lingui/react';
import { ModalFooter } from '@minimalstuff/ui';

import type { Instance } from '#instances/types.ts';
import { RemovalBody } from '#removal/removal_body.tsx';
import { RemovalButtons } from '#removal/removal_buttons.tsx';
import { RemovalHeading } from '#removal/removal_heading.tsx';
import { statusOf } from '#removal/removal_stage.ts';
import { useLateMessage } from '#removal/use_late_message.ts';
import { useRemoval } from '#removal/use_removal.ts';

type RemovalWindowProps = {
	instance: Instance;
	machine: string;
	close: () => void;
};

/** The preview of a removal, then the removal itself. It never forces. */
export function RemovalWindow({
	instance,
	machine,
	close,
}: Readonly<RemovalWindowProps>) {
	/* The modal is drawn from a store: it subscribes to the language itself. */
	useLingui();
	const { name } = instance;
	const { stage, blockedBy, confirm, readAgain } = useRemoval(name, close);
	const status = useLateMessage(statusOf(name, stage, blockedBy));

	return (
		<div className="removal">
			<RemovalHeading instance={instance} machine={machine} />
			<RemovalBody stage={stage} instance={instance} />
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
