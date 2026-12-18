import { describe, expect, it } from 'vitest';

import { readDelay, watchPageActivity } from '#state/page_activity.ts';

describe('readDelay', () => {
	it.each([
		[{ isHidden: false, hasFocus: true }, 5000],
		[{ isHidden: false, hasFocus: false }, 30_000],
		[{ isHidden: true, hasFocus: true }, false],
		[{ isHidden: false, hasFocus: true, isInTransition: true }, 1000],
		[{ isHidden: false, hasFocus: false, isInTransition: true }, 1000],
		[{ isHidden: true, hasFocus: true, isInTransition: true }, false],
	])('should wait %o for %s', (activity, delay) => {
		expect(readDelay(activity)).toBe(delay);
	});
});

describe('watchPageActivity', () => {
	function watch() {
		const page = Object.assign(new EventTarget(), { hidden: false });
		const view = new EventTarget();
		const reports: boolean[] = [];
		const stop = watchPageActivity(
			(isActive) => reports.push(isActive),
			page,
			view
		);
		return { page, view, reports, stop };
	}

	it('should report focus, blur and visibility changes', () => {
		const { page, view, reports } = watch();

		view.dispatchEvent(new Event('blur'));
		view.dispatchEvent(new Event('focus'));
		page.hidden = true;
		page.dispatchEvent(new Event('visibilitychange'));
		page.hidden = false;
		page.dispatchEvent(new Event('visibilitychange'));

		expect(reports).toEqual([false, true, false, true]);
	});

	it('should report nothing once stopped', () => {
		const { view, reports, stop } = watch();

		stop();
		view.dispatchEvent(new Event('focus'));

		expect(reports).toEqual([]);
	});
});
