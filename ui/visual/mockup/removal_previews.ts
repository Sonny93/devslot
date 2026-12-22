/** What the preview of a leftover would say: the listing does not carry it. */

export type LeftoverPreview =
	| { is_removable: true; folder_count: number; database: string }
	| { is_removable: false };

export const LEFTOVER_PREVIEWS: Record<string, LeftoverPreview> = {
	'ancien-import': {
		is_removable: true,
		folder_count: 3,
		database: 'my_links_ancien_import',
	},
	'9-pages-fond': { is_removable: false },
};
