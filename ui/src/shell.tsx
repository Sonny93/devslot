import { Button } from '@minimalstuff/ui';

import { useMachineName } from '#use_machine_name.ts';

export function Shell() {
	const { machineName, isReading, readAgain } = useMachineName();

	return (
		<main>
			<h1>devslot</h1>
			<p>Machine : {machineName ?? 'inconnue'}</p>
			<Button
				startIcon="ms-icon-loading"
				loading={isReading}
				onClick={readAgain}
			>
				Actualiser
			</Button>
		</main>
	);
}
