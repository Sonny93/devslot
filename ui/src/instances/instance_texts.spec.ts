import { describe, expect, it } from 'vitest';

import { buildInstance } from '#instances/instance_factory.ts';
import { rowStatusLineOf } from '#instances/instance_texts.ts';

const READ_AT = '2026-12-17T10:00:00';

describe('rowStatusLineOf', () => {
	it.each([
		[true, "Pas d'app, services en marche"],
		[false, "Pas d'app, services arrêtés"],
		[null, "Pas d'app, services à l’état inconnu"],
	])(
		'should tell the services of an instance without app (running: %s)',
		(servicesRunning, text) => {
			const instance = buildInstance({
				app: undefined,
				services: [{ name: 'redis', running: servicesRunning }],
				services_running: servicesRunning,
			});

			expect(rowStatusLineOf(instance, READ_AT, null).text).toBe(text);
		}
	);

	it('should say nothing of services when the instance has none', () => {
		const instance = buildInstance({ app: undefined, services: [] });

		expect(rowStatusLineOf(instance, READ_AT, null).text).toBe("Pas d'app");
	});
});
