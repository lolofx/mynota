import { defaultTabFor, editedTabs, isProjectedTab, tabOfZone } from './meeting-detail-pane.tabs.support';

describe('detail pane tabs rules', () => {
  it('opens Mes notes while recording or when the meeting is blank', () => {
    expect(defaultTabFor(true, false, 'meeting-notes')).toBe('notes');
    expect(defaultTabFor(false, true, 'meeting-notes')).toBe('notes');
  });

  it('opens the first template otherwise, the transcript without templates', () => {
    expect(defaultTabFor(false, false, 'meeting-notes')).toBe('meeting-notes');
    expect(defaultTabFor(false, false, undefined)).toBe('transcript');
  });

  it('maps file zones to tabs', () => {
    expect(tabOfZone('block:summary:decisions')).toBe('decisions');
    expect(tabOfZone('block:notes')).toBe('notes');
    expect(tabOfZone('block:pasted:3')).toBe('pasted');
    expect(tabOfZone('block:transcript:audio')).toBe('transcript');
    expect(tabOfZone('key:title')).toBeUndefined();
  });

  it('collects the edited tabs without duplicates', () => {
    const tabs = editedTabs(['block:pasted:1', 'block:pasted:2', 'key:tags', 'block:summary:key-points']);
    expect([...tabs].sort()).toEqual(['key-points', 'pasted']);
    expect(editedTabs(undefined).size).toBe(0);
  });

  it('flags projected tabs', () => {
    expect(isProjectedTab('notes')).toBe(true);
    expect(isProjectedTab('pasted')).toBe(true);
    expect(isProjectedTab('decisions')).toBe(false);
  });
});
