import { Alert, Button } from '@minimalstuff/ui';

import { formatClock } from '#format.ts';
import { Icon } from '#shell/icons.tsx';
import { type Failure, bannerMessage } from '#state/reading.ts';

type BannerProps = {
	failure: Failure;
	lastReadAt: string | undefined;
	onRetry: () => void;
};

export function NotAnsweringBanner({
	failure,
	lastReadAt,
	onRetry,
}: Readonly<BannerProps>) {
	const headline = bannerMessage(failure, '');
	const sinceSentence = bannerMessage(failure, formatClock(lastReadAt))
		.slice(headline.length)
		.trim();
	const output = failure.kind === 'listing_failed' ? failure.output : '';

	return (
		<Alert tone="danger" role="alert" icon={false} className="banner">
			<div className="banner-body">
				<Icon name="pulse" />
				<div className="banner-text">
					<p className="banner-headline">{headline}</p>
					{sinceSentence && <p>{sinceSentence}</p>}
					{output && <pre className="banner-output">{output}</pre>}
				</div>
				<Button variant="solid" color="primary" onClick={onRetry}>
					Réessayer
				</Button>
			</div>
		</Alert>
	);
}
