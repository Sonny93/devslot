import { useLingui } from '@lingui/react/macro';
import { CopyButton } from '@minimalstuff/ui';

import { reportCopyFailure } from '#actions/copy_path.ts';

type CopyTextButtonProps = {
	text: string;
	/** What is copied, for screen readers: "the path". */
	subject: string;
};

export function CopyTextButton({
	text,
	subject,
}: Readonly<CopyTextButtonProps>) {
	const { t } = useLingui();

	return (
		<CopyButton value={text} onError={reportCopyFailure}>
			{({ copied, copy }) => (
				<button
					type="button"
					className="button button-link"
					onClick={() => void copy()}
				>
					{copied ? t`Copied` : t`Copy`}
					<span className="visually-hidden"> {subject}</span>
				</button>
			)}
		</CopyButton>
	);
}
