import { describe, expect, it } from 'vitest';

import { hasHiddenCharacter } from '#projects/shell_path.ts';

describe('hasHiddenCharacter', () => {
	it.each(['\n', '\u001B', '\u200B', '\u202E', '\u2066', '\uFEFF'])(
		'should find %j in a path',
		(character) => {
			expect(hasHiddenCharacter(`/dev/a${character}b`)).toBe(true);
		}
	);

	it('should accept spaces, quotes and accents', () => {
		expect(hasHiddenCharacter("/dev/a traiter/l'été")).toBe(false);
	});
});
