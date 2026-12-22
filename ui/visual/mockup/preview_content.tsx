/**
 * `#removal/preview_content.tsx` in the mockup: a worktree that devslot never
 * registered has no data of an instance to speak of.
 */

import type { ComponentProps } from 'react';

import { CheckList } from '#removal/check_list.tsx';
import { checkRowsOf } from '#removal/check_rows.ts';
import { PreviewContent as InstancePreviewContent } from '#ui/src/removal/preview_content.tsx';
import { useTexts } from '#ui/visual/mockup/texts.ts';

const ENV_FILE = '.env';

type PreviewContentProps = ComponentProps<typeof InstancePreviewContent>;

function FolderPreview({ preview }: Readonly<PreviewContentProps>) {
	const texts = useTexts();
	const [before, after] = texts.nothingToLoseFolder.split(ENV_FILE);

	return (
		<>
			<CheckList rows={checkRowsOf(preview, [])} />
			<p className="removal-summary">
				{before}
				<span className="mono">{ENV_FILE}</span>
				{after}
			</p>
		</>
	);
}

export function PreviewContent(props: Readonly<PreviewContentProps>) {
	const isUnregistered = props.instance.ports.length === 0;

	return isUnregistered ? (
		<FolderPreview {...props} />
	) : (
		<InstancePreviewContent {...props} />
	);
}
