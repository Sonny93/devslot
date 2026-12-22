/**
 * Control, zero-width and bidirectional characters: the rule of
 * `is_hidden_character` in `ds`.
 */
const HIDDEN_CHARACTER =
	/[\p{Cc}\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u2069\uFEFF]/u;

export function hasHiddenCharacter(text: string): boolean {
	return HIDDEN_CHARACTER.test(text);
}
