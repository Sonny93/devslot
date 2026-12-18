import type { Instance } from '#instances/types.ts';
import { CheckList } from '#removal/check_list.tsx';
import {
	checkRowsOf,
	nothingToLoseText,
	sharedDatabasesOf,
} from '#removal/check_rows.ts';
import { type Preview, canRemove } from '#removal/preview.ts';
import { RefusalBox } from '#removal/refusal_box.tsx';

const ENV_FILE = '.env';

function NothingToLose({ preview }: Readonly<{ preview: Preview }>) {
	const [before, after] = nothingToLoseText(preview).split(ENV_FILE);
	return (
		<p className="removal-summary">
			{before}
			{after !== undefined && (
				<>
					<span className="mono">{ENV_FILE}</span>
					{after}
				</>
			)}
		</p>
	);
}

type PreviewContentProps = {
	preview: Preview;
	notice: string;
	instance: Instance;
};

export function PreviewContent({
	preview,
	notice,
	instance,
}: Readonly<PreviewContentProps>) {
	const rows = checkRowsOf(preview, sharedDatabasesOf(instance));
	const verdict = canRemove(preview) ? (
		<NothingToLose preview={preview} />
	) : (
		<RefusalBox path={preview.path ?? ''} />
	);

	return (
		<>
			{notice && <p className="tone-warn">{notice}</p>}
			<CheckList rows={rows} />
			{verdict}
		</>
	);
}
