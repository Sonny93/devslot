import { describe, expect, it } from 'vitest';

import {
	blockerSentence,
	keptSentence,
	shellWord,
	terminalCommandOf,
} from '#removal/sentences.ts';

describe('blockerSentence', () => {
	it('should give each blocker code its own sentence', () => {
		const codes = [
			'unexamined',
			'uncommitted_changes',
			'unreachable_commits',
			'session',
			'process',
			'locked',
			'main_checkout',
			'changed',
			'busy',
			'git_failed',
			'app_not_stopped',
		];

		const sentences = codes.map((code) => blockerSentence({ code }));

		expect(new Set(sentences).size).toBe(codes.length);
		expect(sentences.join(' ')).not.toContain('autre raison');
		expect(sentences.join(' ')).not.toMatch(/force/i);
	});

	it('should name a code it does not know', () => {
		expect(blockerSentence({ code: 'brand_new' })).toBe(
			'autre raison (brand_new).'
		);
	});

	it('should name a session without a title by its id', () => {
		expect(
			blockerSentence({ code: 'session', id: '0b6c1a52', title: null })
		).toContain('0b6c1a52');
	});
});

describe('keptSentence', () => {
	it('should say when devslot kept the worktree and why', () => {
		expect(keptSentence({ code: 'locked', date: '2026-12-01' })).toBe(
			'Gardé par devslot le 2026-12-01 : il était verrouillé.'
		);
	});
});

describe('terminalCommandOf', () => {
	it('should quote a path so the command can be pasted, never forced', () => {
		expect(shellWord("/home/me/it's")).toBe("'/home/me/it'\\''s'");
		expect(terminalCommandOf('/home/me/my dir')).toBe(
			"ds worktree rm '/home/me/my dir'"
		);
	});
});
