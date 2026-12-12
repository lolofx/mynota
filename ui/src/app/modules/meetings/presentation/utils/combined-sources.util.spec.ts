import { countSources, offerableTemplates } from './combined-sources.util';

describe('combined-sources.util', () => {
  const options = [{ name: 'key-points' }, { name: 'divergences' }];

  it('counts the audio transcript and the imported ones', () => {
    expect(countSources(true, 0)).toBe(1);
    expect(countSources(true, 2)).toBe(3);
    expect(countSources(false, 1)).toBe(1);
    expect(countSources(false, 0)).toBe(0);
  });

  it('hides divergences with fewer than two sources', () => {
    expect(offerableTemplates(options, 1).map((o) => o.name)).toEqual(['key-points']);
  });

  it('offers divergences with two sources or more', () => {
    expect(offerableTemplates(options, 2).map((o) => o.name)).toEqual(['key-points', 'divergences']);
  });
});
