/** The words the mockup adds, outside the catalog of the interface. */

import type { CheckoutKind } from '#ui/visual/mockup/inventory.ts';

export type Plural = { one: string; other: string };

export const french = {
	locale: 'fr',
	ready: 'prêt',
	toConfigure: 'à configurer',
	otherRepositories: {
		one: '# autre dépôt',
		other: '# autres dépôts',
	},
	partialList:
		'Liste partielle\u00a0: trop de dossiers à parcourir, des dépôts peuvent manquer.',
	lastLanding: 'Dernière livraison\u00a0:',
	towards: 'vers',
	pushed: 'poussée',
	notPushed: 'non poussée',
	landedOn: 'le',
	remoteDeleted: 'branche distante supprimée',
	remoteKept: 'branche distante gardée',
	reasons: {
		'non-fast-forward': 'la base distante a avancé',
		network: 'réseau',
	} as Record<string, string>,
	twins: (name: string) => `Deux dépôts s’appellent ${name}. Celui-ci\u00a0:`,
	kinds: {
		worktree: 'non inscrit',
		clone: 'clone',
		leftover: 'reste',
		broken_link: 'lien cassé',
	} as Record<CheckoutKind, string>,
	otherFolders: {
		one: '# autre dossier',
		other: '# autres dossiers',
	},
	folderKinds: {
		worktree: {
			one: '# worktree non inscrit',
			other: '# worktrees non inscrits',
		},
		clone: { one: '# clone', other: '# clones' },
		leftover: { one: '# reste', other: '# restes' },
		broken_link: { one: '# lien cassé', other: '# liens cassés' },
	} as Record<CheckoutKind, Plural>,
	colon: '\u00a0:',
	clonesListed: 'Listé seulement\u00a0: devslot ne gère pas les clones.',
	emptyLeftover: 'Aucun fichier, seulement des dossiers vides.',
	removeLeftover: 'Supprimer…',
	leftoverWithFiles:
		'Ce dossier contient des fichiers que git ne peut pas vérifier. Cette commande les liste, puis demande confirmation\u00a0:',
	brokenLink:
		'Le dépôt de ce worktree est introuvable\u00a0: déplacé, supprimé, ou disque absent. Il peut contenir du travail en cours. S’il a été déplacé, lancez depuis son nouvel emplacement\u00a0:',
	commandSubject: (name: string) => `la commande pour ${name}`,
	noWorktree: 'Aucun worktree pour ce projet.',
	notConfigured:
		'devslot n’est pas encore configuré ici. Dans un terminal\u00a0:',
	initHelp: 'ds init propose la configuration, ds doctor dit ce qui manque.',
	leftoverTitle: (name: string) => `Supprimer le reste ${name}\u00a0?`,
	leftoverProject: (project: string, machine: string) =>
		`Projet ${project} sur ${machine}`,
	labels: {
		ok: 'OK',
		folder: 'Dossier',
		database: 'Base',
		kept: 'Gardé',
		blocked: 'Bloque',
	},
	noFile: 'Aucun fichier dans le dossier',
	noSession: 'Aucune session Claude Code dedans',
	noProcess: 'Aucun processus dedans',
	emptyFolders: {
		one: '# dossier vide supprimé',
		other: '# dossiers vides supprimés',
	},
	databaseRemoved: (database: string) =>
		`${database} sur le postgres partagé\u00a0: supprimée avec lui`,
	keptRest: 'Les branches git et tout le reste',
	nothingToLoseFolder:
		'Rien à perdre d’après devslot. Les fichiers ignorés (.env, bases locales) partent avec le dossier.',
	onlyListed: 'Seul ce qui est listé ci-dessus est supprimé.',
	rootOwned:
		'Ces dossiers appartiennent à root\u00a0: devslot ne peut pas les supprimer.',
	takeBack: 'Reprenez le dossier dans un terminal, puis revenez\u00a0:',
	cancel: 'Annuler',
	close: 'Fermer',
	remove: 'Supprimer',
	removing: 'Suppression…',
	removed: (name: string) => `${name} supprimé`,
	mockup: 'Maquette',
	darkTheme: 'Sombre',
	partialSwitch: 'Liste partielle',
};

export type Texts = typeof french;
