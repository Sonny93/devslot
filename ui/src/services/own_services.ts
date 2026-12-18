/** The services an instance runs for itself, off the shared servers. */

import { UNKNOWN_TEXT, safeLink } from '#format.ts';
import { instancesOf } from '#instances/instances.ts';
import type { Instance, Listing, Service } from '#instances/types.ts';

const BUILT_IMAGE_TEXT = 'image construite par le projet';

type OwnService = { name: string; facts: string; openUrl: string | null };

type OwnServices = { instance: Instance; services: OwnService[] };

export type OwnServicesView = {
	groups: OwnServices[];
	/** The instances whose services are not read yet. */
	unread: Instance[];
};

function imageTextOf({ image, build }: Service): string {
	if (typeof image === 'string') return image;
	return build === true ? BUILT_IMAGE_TEXT : `image ${UNKNOWN_TEXT}`;
}

function stateTextOf({ running }: Service): string {
	if (running === true) return 'en marche';
	return running === false ? 'arrêté' : 'état inconnu';
}

function serviceOf({ ports }: Instance, service: Service): OwnService {
	const published = ports.filter(
		(port) =>
			port.kind === 'service' && port.service === service.name && !port.shared
	);
	const facts = [
		imageTextOf(service),
		stateTextOf(service),
		...published.map(({ port }) => `port ${port}`),
	];
	const links = published.map(({ url }) => safeLink(url, 'local'));
	return {
		name: service.name,
		facts: facts.join(', '),
		openUrl: links.find((link) => link !== null) ?? null,
	};
}

export function ownServicesOf(listing: Listing | undefined): OwnServicesView {
	const instances = instancesOf(listing);
	const groups = instances.flatMap((instance) => {
		const services = instance.services ?? [];
		if (services.length === 0) return [];
		return {
			instance,
			services: services.map((service) => serviceOf(instance, service)),
		};
	});
	const unread = instances.filter((instance) => !instance.services);
	return { groups, unread };
}
