import type { CheckRow } from '#removal/check_rows.ts';
import type { LeftoverPreview } from '#ui/visual/mockup/removal_previews.ts';
import { type Texts, countText } from '#ui/visual/mockup/texts.ts';

export function leftoverRows(
	texts: Texts,
	preview: LeftoverPreview
): CheckRow[] {
	const { labels } = texts;
	if (!preview.is_removable) {
		return [{ tone: 'blocked', label: labels.blocked, text: texts.rootOwned }];
	}
	const emptied = countText(texts, texts.emptyFolders, preview.folder_count);
	const database = texts.databaseRemoved(preview.database);
	return [
		{ tone: 'ok', label: labels.ok, text: texts.noFile },
		{ tone: 'ok', label: labels.ok, text: texts.noSession },
		{ tone: 'ok', label: labels.ok, text: texts.noProcess },
		{ tone: 'fate', label: labels.folder, text: emptied },
		{ tone: 'fate', label: labels.database, text: database },
		{ tone: 'fate', label: labels.kept, text: texts.keptRest },
	];
}
