import { describe, expect, it } from 'vitest';

import { checkRowsOf } from '#removal/check_rows.ts';
import { buildPreview } from '#removal/preview_factory.ts';

const gone = buildPreview({
	folder: 'missing',
	branch: null,
	remains: { containers: ['app-db-1'], volumes: ['app_data'], app: 'failed' },
	shared_databases: [{ server: 'devslot-postgres-17', database: 'app_1' }],
});

function textsOf(preview: typeof gone): string[] {
	return checkRowsOf(preview, []).map((row) => `${row.label}: ${row.text}`);
}

describe('checkRowsOf for a missing folder', () => {
	it('should list what is left', () => {
		expect(textsOf(gone)).toEqual([
			"Dossier: Le dossier n'existe plus.",
			'Conteneurs: app-db-1',
			'Volumes: app_data',
			'Base: app_1 sur le serveur partagé devslot-postgres-17',
			'App: en échec, son unité est supprimée',
		]);
	});

	it('should list the processes the removal stops', () => {
		const running = { ...gone, will_stop: [{ pid: 4100, comm: 'node' }] };

		expect(textsOf(running)).toContain('Arrêtés: node (pid 4100)');
	});

	it('should say when only the entry is left', () => {
		const empty = {
			...gone,
			remains: { containers: [], volumes: [], app: null },
			shared_databases: [],
		};

		expect(textsOf(empty)).toContain(
			"OK: Il ne reste que l'entrée dans la liste."
		);
	});

	it('should say that Docker or systemd did not answer when unexamined', () => {
		const unexamined = {
			...gone,
			remains: undefined,
			shared_databases: [],
			removable: false,
			blockers: [{ code: 'unexamined' }],
		};

		expect(textsOf(unexamined)).toContain(
			"Bloque: Docker ou systemd n'a pas répondu : impossible de savoir ce qui reste."
		);
	});
});
