import { describe, expect, it } from 'vitest';

import { buildInstance } from '#instances/instance_factory.ts';
import { ownServicesOf } from '#services/own_services.ts';

describe('ownServicesOf', () => {
	it('should list the own services with image, state and published ports', () => {
		const instance = buildInstance({
			ports: [
				{
					var: 'MAIL_UI',
					port: 20053,
					kind: 'service',
					service: 'mailpit',
					url: 'http://localhost:20053',
				},
			],
			services: [
				{ name: 'mailpit', image: 'axllent/mailpit:v1.28', running: false },
				{ name: 'worker', image: null, build: true, running: null },
			],
		});

		const [group] = ownServicesOf({ instances: [instance] }).groups;

		expect(group?.services).toEqual([
			{
				name: 'mailpit',
				facts: 'axllent/mailpit:v1.28, arrêté, port 20053',
				openUrl: 'http://localhost:20053/',
			},
			{
				name: 'worker',
				facts: 'image construite par le projet, état inconnu',
				openUrl: null,
			},
		]);
	});

	it('should tell an instance without services from one not read yet', () => {
		const without = buildInstance({ name: 'a', services: [] });
		const unread = buildInstance({ name: 'b' });

		const view = ownServicesOf({ instances: [without, unread] });

		expect(view).toEqual({ groups: [], unread: [unread] });
	});
});
