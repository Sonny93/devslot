import { describe, expect, it } from 'vitest';

import { followColorScheme } from '#theme/color_scheme.ts';

describe('followColorScheme', () => {
	it('should follow the system setting and its changes', () => {
		const darkScheme = Object.assign(new EventTarget(), { matches: true });
		const applied: [string, boolean | undefined][] = [];
		const classList = {
			toggle: (name: string, isOn?: boolean) => {
				applied.push([name, isOn]);
				return isOn ?? false;
			},
		};

		followColorScheme(darkScheme, { classList });
		darkScheme.matches = false;
		darkScheme.dispatchEvent(new Event('change'));

		expect(applied).toEqual([
			['dark', true],
			['dark', false],
		]);
	});
});
