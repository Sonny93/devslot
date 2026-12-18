import { t } from '@lingui/core/macro';
import { Trans, useLingui } from '@lingui/react/macro';

import { servicesOf } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { SERVICES_HASH } from '#route/fragment.ts';

function stateOf(isRunning: boolean | null): string {
	if (isRunning === null) {
		return t`unknown state`;
	}
	return isRunning ? t`running` : t({ message: 'stopped', context: 'service' });
}

/** The services of the instance, then the shared ones it uses. */
export function ServicesValue({ instance }: Readonly<{ instance: Instance }>) {
	const { t } = useLingui();
	const { own, shared } = servicesOf(instance);
	const texts = [
		...own.map(({ name, running }) => `${name} (${stateOf(running)})`),
		...shared.map(({ name, port }) => t`${name} shared (port ${port})`),
	];
	if (texts.length === 0) {
		return t({ message: 'none', context: 'masculine' });
	}

	return (
		<>
			{texts.join(', ')}
			{shared.length > 0 && (
				<a className="text-link" href={SERVICES_HASH}>
					<Trans>View the services</Trans>
				</a>
			)}
		</>
	);
}
