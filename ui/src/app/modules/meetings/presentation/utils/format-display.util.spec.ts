import { registerTranslator } from '../../../../i18n/tr';
import {
  formatTemplateDescription,
  transcriptTabLabel,
  untitledMeetingLabel,
  formatMeetingHeadingDate,
  formatMeetingListMeta,
  formatMeetingTitle,
  formatMinutesLong,
  formatMinutesShort,
  formatMmSs,
  formatRelativeDay,
  formatShortDate,
  formatTemplateLabel,
} from './format-display.util';

describe('formatMmSs', () => {
  it('zero-pads minutes and seconds', () => {
    expect(formatMmSs(65)).toBe('01:05');
  });

  it('clamps negative durations to zero', () => {
    expect(formatMmSs(-5)).toBe('00:00');
  });
});

describe('formatMinutesShort', () => {
  it('rounds to the nearest whole minute with an m suffix', () => {
    expect(formatMinutesShort(32 * 60 + 10)).toBe('32m');
  });

  it('rounds up at the half-minute boundary', () => {
    expect(formatMinutesShort(90)).toBe('2m');
  });
});

describe('formatMinutesLong', () => {
  it('renders the full "min" word', () => {
    expect(formatMinutesLong(32 * 60)).toBe('32 min');
  });
});

describe('formatShortDate', () => {
  it('renders day-then-month, locale-independent', () => {
    expect(formatShortDate(new Date(2026, 7, 27))).toBe('27 Aug');
  });
});

describe('formatRelativeDay', () => {
  const now = new Date(2026, 7, 27, 16, 0);

  it('renders HH:MM for a date on the same calendar day as now', () => {
    const sameDay = new Date(2026, 7, 27, 14, 2);
    expect(formatRelativeDay(sameDay, now)).toBe('14:02');
  });

  it('renders "Yest." for the previous calendar day', () => {
    const yesterday = new Date(2026, 7, 26, 11, 30);
    expect(formatRelativeDay(yesterday, now)).toBe('Yest.');
  });

  it('renders a short date for anything older than yesterday', () => {
    const lastWeek = new Date(2026, 7, 20, 9, 0);
    expect(formatRelativeDay(lastWeek, now)).toBe('20 Aug');
  });
});

describe('formatMeetingListMeta', () => {
  it('joins the relative day and short duration with a middle dot', () => {
    const now = new Date(2026, 7, 27, 16, 0);
    const createdAt = new Date(2026, 7, 27, 14, 2);
    expect(formatMeetingListMeta(createdAt, 32 * 60, now)).toBe('14:02 · 32m');
  });
});

describe('formatMeetingHeadingDate', () => {
  it('renders short date then HH:MM', () => {
    expect(formatMeetingHeadingDate(new Date(2026, 7, 27, 14, 2))).toBe('27 Aug, 14:02');
  });
});

describe('formatMeetingTitle', () => {
  it('returns the title unchanged when non-empty', () => {
    expect(formatMeetingTitle('Standup')).toBe('Standup');
  });

  it('falls back to the untitled-meeting label when the title is empty', () => {
    expect(formatMeetingTitle('')).toBe(untitledMeetingLabel());
  });

  it('falls back to the untitled-meeting label when the title is whitespace-only', () => {
    expect(formatMeetingTitle('   ')).toBe(untitledMeetingLabel());
  });
});

describe('formatTemplateLabel', () => {
  it('never uses the template description as the tab label — regression for the prose-tab bug', () => {
    const label = formatTemplateLabel({
      name: 'meeting-notes',
      description: 'A long, human-written sentence describing this template in detail.',
      prompt: 'p',
      label: 'Minutes',
      emoji: '📝',
    });

    expect(label).not.toContain('long, human-written sentence');
    expect(label).toBe('📝 Minutes');
  });

  it('composes emoji + label when both are present', () => {
    expect(
      formatTemplateLabel({ name: 'meeting-notes', description: 'ignored', prompt: 'p', label: 'Minutes', emoji: '📝' }),
    ).toBe('📝 Minutes');
  });

  it('falls back to emoji + title-cased name when only emoji is present', () => {
    expect(formatTemplateLabel({ name: 'meeting-notes', description: 'ignored', prompt: 'p', emoji: '📝' })).toBe(
      '📝 Meeting Notes',
    );
  });

  it('falls back to the generic emoji + label when only label is present', () => {
    expect(formatTemplateLabel({ name: 'meeting-notes', description: 'ignored', prompt: 'p', label: 'Minutes' })).toBe(
      '🗒️ Minutes',
    );
  });

  it('falls back to the generic emoji + title-cased name when neither emoji nor label is present', () => {
    expect(formatTemplateLabel({ name: 'action-items', description: 'ignored', prompt: 'p' })).toBe('🗒️ Action Items');
  });

  it('exposes a static, prefixed label for the transcript tab', () => {
    expect(transcriptTabLabel()).toBe('📄 Transcript');
  });
});

describe('built-in template text in the interface language', () => {
  beforeEach(() => registerTranslator((key) => `fr:${key}`));
  afterEach(() => registerTranslator(null));

  const stock = {
    name: 'key-points',
    label: 'Key Points',
    emoji: '🔑',
    description: 'Extract the key points discussed in the meeting as a concise bullet list.',
    prompt: 'p',
  };

  it('translates the label and the tooltip of a built-in template that still has its stock text', () => {
    expect(formatTemplateLabel(stock)).toBe('🔑 fr:templates.key-points.label');
    expect(formatTemplateDescription(stock)).toBe('fr:templates.key-points.description');
  });

  it('keeps the text of a built-in template the user edited', () => {
    const edited = { ...stock, label: 'Faits marquants', description: 'Mon texte' };

    expect(formatTemplateLabel(edited)).toBe('🔑 Faits marquants');
    expect(formatTemplateDescription(edited)).toBe('Mon texte');
  });

  it('keeps the text of a template the user wrote', () => {
    const own = { name: 'retro', label: 'Retro', emoji: '🔁', description: 'Sprint retro', prompt: 'p' };

    expect(formatTemplateLabel(own)).toBe('🔁 Retro');
    expect(formatTemplateDescription(own)).toBe('Sprint retro');
  });
});
