import { describe, expect, it } from 'vitest';
import { isCredentialError, splitMessage } from './ErrorBanner';

describe('splitMessage', () => {
  it('separates what happened from what to do', () => {
    expect(
      splitMessage(
        'The gateway rejected phase 1 authentication: check the group PSK and the group id',
      ),
    ).toEqual({
      what: 'The gateway rejected phase 1 authentication',
      next: 'Check the group PSK and the group id',
    });
  });

  it('keeps a message without a colon whole', () => {
    expect(splitMessage('Wrong XAuth username or password')).toEqual({
      what: 'Wrong XAuth username or password',
      next: null,
    });
    expect(splitMessage(': nothing before')).toEqual({ what: ': nothing before', next: null });
  });
});

describe('isCredentialError', () => {
  it('goes by the kind of error, not by its text', () => {
    const error = (
      kind: 'credentials' | 'missingCredentials' | 'negotiation',
      message: string,
    ) => ({
      kind,
      message,
      details: [],
    });
    expect(isCredentialError(error('credentials', 'Wrong username or password (EAP)'))).toBe(true);
    expect(isCredentialError(error('missingCredentials', ''))).toBe(true);
    expect(
      isCredentialError(error('negotiation', 'The gateway accepted none of the phase 1 proposals')),
    ).toBe(false);
  });
});
