import { describe, expect, it } from 'vitest';

import { leftoverRowsOf } from '#removal/leftover_rows.ts';
import type { Preview } from '#removal/preview.ts';
import { buildPreview } from '#removal/preview_factory.ts';

function textsOf(preview: Preview): string[] {
	return leftoverRowsOf(preview).map((row) => `${row.label}: ${row.text}`);
}

describe('leftoverRowsOf', () => {
	it('should say what was checked, then what goes and what stays', () => {
		const empty = buildPreview({ empty_folders: 1, instance: null });

		expect(textsOf(empty)).toEqual([
			'OK: Aucun fichier dans le dossier',
			'OK: Aucune session Claude Code dedans',
			'OK: Aucun processus dedans',
			'Dossier: 1 dossier vide supprimé',
			'Gardé: Les branches git et tout le reste',
		]);
	});

	it('should list the data that goes with the instance of the folder', () => {
		const tracked = buildPreview({
			empty_folders: 2,
			instance: 'app',
			remains: { containers: [], volumes: ['app_data'], app: null },
			shared_databases: [{ server: 'devslot-postgres-17', database: 'app' }],
		});

		expect(textsOf(tracked)).toEqual(
			expect.arrayContaining([
				'Volumes: app_data',
				'Base: app sur le serveur partagé devslot-postgres-17',
			])
		);
	});

	it('should only give what blocks a removal', () => {
		const blocked = buildPreview({
			removable: false,
			blockers: [{ code: 'holds_files', count: 2 }, { code: 'unexamined' }],
		});

		expect(textsOf(blocked)).toEqual([
			'Bloque: Il contient 2 fichiers que git ne peut pas vérifier.',
			'Bloque: devslot n’a pas pu tout vérifier\u00a0: le contenu de ce dossier est inconnu.',
		]);
	});
});
