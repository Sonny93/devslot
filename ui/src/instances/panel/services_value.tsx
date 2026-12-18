import { servicesOf } from '#instances/instances.ts';
import type { Instance } from '#instances/types.ts';
import { SERVICES_HASH } from '#route/fragment.ts';

function stateOf(isRunning: boolean | null): string {
	if (isRunning === null) {
		return 'état inconnu';
	}
	return isRunning ? 'en marche' : 'arrêté';
}

/** The services of the instance, then the shared ones it uses. */
export function ServicesValue({ instance }: Readonly<{ instance: Instance }>) {
	const { own, shared } = servicesOf(instance);
	const texts = [
		...own.map(({ name, running }) => `${name} (${stateOf(running)})`),
		...shared.map(({ name, port }) => `${name} partagé (port ${port})`),
	];
	if (texts.length === 0) {
		return 'aucun';
	}

	return (
		<>
			{texts.join(', ')}
			{shared.length > 0 && (
				<a className="text-link" href={SERVICES_HASH}>
					Voir les services
				</a>
			)}
		</>
	);
}
