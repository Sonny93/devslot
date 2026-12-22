import type { ReactNode } from 'react';

import { kindTagText } from '#projects/kind_texts.ts';
import type { Checkout } from '#projects/types.ts';

type RowContentProps = {
	checkout: Checkout;
	heading: string;
	/** A muted sentence under the path. */
	remark?: string;
	controls?: ReactNode;
	note?: ReactNode;
};

/** The layout of an instance row, for a folder that has none. */
export function RowContent({
	checkout,
	heading,
	remark,
	controls,
	note,
}: Readonly<RowContentProps>) {
	const { kind, branch, path } = checkout;
	const tagClass = kind === 'broken_link' ? 'tag tag-idle' : 'tag';

	return (
		<div className="row-body">
			<div className="row-top">
				<div className="row-main">
					<div className="row-heading">
						<span className="row-title" data-may-break="path">
							{heading}
						</span>
						<span className={tagClass}>{kindTagText(kind)}</span>
					</div>
					<div className="row-status muted-small">
						{branch && (
							<span className="mono" data-may-break="branch">
								{branch}
							</span>
						)}
						<span className="mono" data-may-break="path">
							{path}
						</span>
					</div>
					{remark && <p className="row-remark muted-small">{remark}</p>}
				</div>
				{controls && (
					<div className="row-aside row-aside-end">
						<div className="row-controls">{controls}</div>
					</div>
				)}
			</div>
			{note}
		</div>
	);
}
