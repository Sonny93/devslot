import { Trans } from '@lingui/react/macro';
import { Alert, Button } from '@minimalstuff/ui';
import { type RefObject, useLayoutEffect, useRef } from 'react';

import { formatClock } from '#format.ts';
import { Icon } from '#shell/icons.tsx';
import { type Failure, bannerMessage } from '#state/reading.ts';

type BannerProps = {
	failure: Failure;
	lastReadAt: string | undefined;
	onRetry: () => void;
	/** Takes the focus the banner holds when it goes away. */
	fallbackFocusRef: RefObject<HTMLElement | null>;
};

export function NotAnsweringBanner({
	failure,
	lastReadAt,
	onRetry,
	fallbackFocusRef,
}: Readonly<BannerProps>) {
	const bodyRef = useRef<HTMLDivElement>(null);
	useLayoutEffect(() => {
		const body = bodyRef.current;
		const fallback = fallbackFocusRef.current;
		return () => {
			if (body?.contains(document.activeElement)) {
				fallback?.focus({ preventScroll: true });
			}
		};
	}, [fallbackFocusRef]);

	const headline = bannerMessage(failure, '');
	const sinceSentence = bannerMessage(failure, formatClock(lastReadAt))
		.slice(headline.length)
		.trim();
	const output = failure.kind === 'listing_failed' ? failure.output : '';

	return (
		<Alert tone="danger" icon={false} className="banner">
			<div className="banner-body" ref={bodyRef}>
				<Icon name="pulse" />
				<div className="banner-text">
					<p className="banner-headline" role="alert">
						{headline}
					</p>
					{sinceSentence && <p>{sinceSentence}</p>}
					{output && <pre className="banner-output">{output}</pre>}
				</div>
				<Button variant="solid" color="primary" onClick={onRetry}>
					<Trans>Try again</Trans>
				</Button>
			</div>
		</Alert>
	);
}
