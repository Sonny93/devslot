import { Trans } from '@lingui/react/macro';

import { CheckList } from '#removal/check_list.tsx';
import { checkRowsOf, nothingToLoseText } from '#removal/check_rows.ts';
import { leftoverRowsOf } from '#removal/leftover_rows.ts';
import { type Preview, canRemove } from '#removal/preview.ts';
import { RefusalBox } from '#removal/refusal_box.tsx';
import type { RemovalSubject } from '#removal/removal_subject.ts';

const ENV_FILE = '.env';

type VerdictProps = { preview: Preview; subject: RemovalSubject };

function Verdict({ preview, subject }: Readonly<VerdictProps>) {
	if (!canRemove(preview)) {
		return (
			<RefusalBox
				path={preview.path ?? ''}
				subject={subject}
				blockers={preview.blockers}
			/>
		);
	}
	if (subject.kind === 'leftover') {
		return (
			<p className="removal-summary">
				<Trans>Only what is listed above is deleted.</Trans>
			</p>
		);
	}
	return <NothingToLose preview={preview} />;
}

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
	subject: RemovalSubject;
};

export function PreviewContent({
	preview,
	notice,
	subject,
}: Readonly<PreviewContentProps>) {
	const rows =
		subject.kind === 'leftover'
			? leftoverRowsOf(preview)
			: checkRowsOf(preview, subject.databases);

	return (
		<>
			{notice && <p className="tone-warn">{notice}</p>}
			<CheckList rows={rows} />
			<Verdict preview={preview} subject={subject} />
		</>
	);
}
