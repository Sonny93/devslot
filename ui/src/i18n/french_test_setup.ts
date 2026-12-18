/** Unit tests read the page in French unless a file activates English. */

import { i18n } from '@lingui/core';

import { messages as englishMessages } from '#locales/en.po';
import { messages as frenchMessages } from '#locales/fr.po';

i18n.load({ en: englishMessages, fr: frenchMessages });
i18n.activate('fr');
