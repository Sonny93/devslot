import { describe, expect, it } from 'vitest';

import { buildInstance } from '#instances/instance_factory.ts';
import {
	checkRowsOf,
	nothingToLoseText,
	sharedDatabasesOf,
} from '#removal/check_rows.ts';
import type { Preview } from '#removal/preview.ts';
import { buildPreview } from '#removal/preview_factory.ts';

function textsOf(preview: Preview) {
	return checkRowsOf(preview, []).map(({ label, text }) => `${label} ${text}`);
}

describe('checkRowsOf', () => {
	it('should list every check as passed and the fate of the branch', () => {
		expect(textsOf(buildPreview())).toEqual([
			'OK Aucune modification non commitée',
			'OK Aucun commit introuvable ailleurs',
			'OK Aucune session Claude Code dedans',
			'OK Aucun processus dedans',
			'Branche feat est fusionnée : supprimée aussi',
		]);
	});

	it('should replace a failed check and say nothing of the fate', () => {
		const preview = buildPreview({
			removable: false,
			blockers: [{ code: 'unreachable_commits', count: 2 }],
		});

		expect(textsOf(preview)).toEqual([
			'OK Aucune modification non commitée',
			'Bloque 2 commits introuvables ailleurs : ils seraient perdus.',
			'OK Aucune session Claude Code dedans',
			'OK Aucun processus dedans',
		]);
	});

	it.each(['unexamined', 'main_checkout', 'brand_new'])(
		'should claim no passed check beside the blocker %s',
		(code) => {
			const preview = buildPreview({ removable: false, blockers: [{ code }] });

			expect(checkRowsOf(preview, []).map(({ tone }) => tone)).toEqual([
				'blocked',
			]);
		}
	);

	it('should list the processes the removal stops and leaves', () => {
		const preview = buildPreview({
			will_stop: [{ pid: 4100, comm: 'node' }],
			left_running: [{ pid: 12, comm: 'tmux' }],
		});

		expect(textsOf(preview).slice(3)).toEqual([
			'OK Aucun autre programme dedans',
			'Branche feat est fusionnée : supprimée aussi',
			'Arrêtés node (pid 4100)',
			'Laissés tmux (pid 12)',
		]);
	});

	it('should name the shared databases the instance ports point to', () => {
		const shared = {
			server: 'postgres',
			database: 'app_feat',
			test_database: 'app_feat_test',
		};
		const instance = buildInstance({
			ports: [
				{ var: 'DB_PORT', port: 20001, kind: 'service', shared },
				{
					var: 'SMTP_PORT',
					port: 20003,
					kind: 'service',
					shared: { server: 'mailpit' },
				},
			],
		});

		const rows = checkRowsOf(buildPreview(), sharedDatabasesOf(instance));

		expect(rows.filter(({ label }) => label === 'Base')).toEqual([
			{
				tone: 'fate',
				label: 'Base',
				text: 'app_feat et app_feat_test sur le serveur partagé postgres : supprimées avec lui',
			},
		]);
	});
});

describe('nothingToLoseText', () => {
	it('should speak of the ignored files only when they are deleted', () => {
		const preview = buildPreview({ deletes_ignored_files: false });

		expect(nothingToLoseText(buildPreview())).toContain('fichiers ignorés');
		expect(nothingToLoseText(preview)).toBe("Rien à perdre d'après devslot.");
	});

	it('should speak of no instance data for a folder without instance', () => {
		const unregistered = buildPreview({ instance: null });

		expect(nothingToLoseText(unregistered)).not.toContain('instance');
	});
});
