import { mockIPC } from '@tauri-apps/api/mocks';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { App } from '@/App';
import type {
  Connection,
  CredentialField,
  CredentialsInput,
  CredentialsStatus,
  ProfileSummary,
  UiError,
} from '@/bindings';

const work: ProfileSummary = {
  id: 'trabalho',
  name: 'VPN do trabalho',
  gateway: 'vpn.example.com',
  usesXauth: true,
  otp: false,
  remoteTs: ['192.0.2.0/24'],
  security: 'weak',
};
const lab: ProfileSummary = { ...work, id: 'laboratorio', name: 'Laboratório' };

const connection: Connection = {
  profileId: 'trabalho',
  established: true,
  gateway: '203.0.113.10',
  vip: '198.51.100.10',
  remoteTs: ['192.0.2.0/24'],
  establishedSecs: 3,
  bytesIn: 2048,
  bytesOut: 1024,
};

const wrongPassword: UiError = {
  kind: 'credentials',
  message: 'the gateway rejected the XAuth username or password',
  details: [],
};

interface Backend {
  status?: Partial<CredentialsStatus>;
  profiles?: ProfileSummary[];
  /** The gateway's answer to `connect`. */
  connectError?: UiError;
  saveError?: UiError;
  connected?: boolean;
}

/** Fakes Rust and records what the interface asked it to do. */
function mockBackend({
  status,
  profiles = [work],
  connectError,
  saveError,
  connected = false,
}: Backend = {}) {
  const calls = {
    connect: [] as Array<{
      profileId: string;
      credentials: CredentialsInput;
      remember: boolean;
    }>,
    save: [] as Array<{
      profileId: string;
      credentials: CredentialsInput;
      askEveryTime: CredentialField[];
    }>,
    order: [] as string[],
  };
  let active = connected;
  mockIPC((cmd, args) => {
    switch (cmd) {
      case 'list_profiles':
        return { profiles, broken: [] };
      case 'status':
        return active ? connection : null;
      case 'credentials_status':
        return {
          required: ['psk', 'xauthUser', 'xauthPassword'],
          stored: ['psk', 'xauthUser', 'xauthPassword'],
          askEveryTime: [],
          maskedUser: 'us***lo',
          keyringAvailable: true,
          clientCertificate: null,
          ...status,
        } satisfies CredentialsStatus;
      case 'save_credentials':
        calls.order.push('save');
        calls.save.push(args as unknown as (typeof calls.save)[number]);
        if (saveError) throw saveError;
        return null;
      case 'connect':
        calls.order.push('connect');
        calls.connect.push(args as unknown as (typeof calls.connect)[number]);
        if (connectError) throw connectError;
        active = true;
        return connection;
      default:
        return null;
    }
  });
  return calls;
}

async function openEditor() {
  await userEvent.click(await screen.findByRole('button', { name: 'Edit credentials' }));
  return screen.findByRole('dialog', { name: 'Edit credentials' });
}

const save = () => screen.getByRole('button', { name: 'Save' });
const saveAndConnect = () => screen.getByRole('button', { name: 'Save and connect' });
/** The "Ask every time" boxes, in the order of the fields. */
const askBox = (field: 'user' | 'password' | 'psk') =>
  screen.getAllByRole('checkbox', { name: 'Ask every time' })[
    { user: 0, password: 1, psk: 2 }[field]
  ] as HTMLElement;

beforeEach(() => localStorage.clear());

describe('editing the credentials', () => {
  it('shows what is stored without its value, and saves nothing by itself', async () => {
    const calls = mockBackend();
    render(<App />);
    const dialog = await openEditor();

    for (const label of ['Username', 'Password', 'Group PSK']) {
      expect(within(dialog).getByLabelText(label)).toHaveValue('');
      expect(within(dialog).getByLabelText(label)).toHaveAttribute('placeholder', 'blank = keep');
    }
    expect(within(dialog).getByText('us***lo')).toBeInTheDocument();
    expect(within(dialog).getAllByText('in the keyring')).toHaveLength(2);
    expect(save()).toBeDisabled();
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(calls.order).toEqual([]);
  });

  it('"Save" stores only the changed password and does not connect', async () => {
    const calls = mockBackend();
    render(<App />);
    const dialog = await openEditor();
    await userEvent.type(screen.getByLabelText('Password'), 'senha-nova');
    await userEvent.click(save());

    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(await screen.findByText('Credentials saved')).toBeInTheDocument();
    expect(calls.save).toEqual([
      { profileId: 'trabalho', credentials: { xauthPassword: 'senha-nova' }, askEveryTime: [] },
    ]);
    expect(calls.connect).toEqual([]);
  });

  it('"Save and connect" leaves the storing to the connection that the gateway accepts', async () => {
    const calls = mockBackend();
    render(<App />);
    await openEditor();
    await userEvent.type(screen.getByLabelText('Password'), 'senha-nova');
    await userEvent.click(saveAndConnect());

    expect(await screen.findByText('Connected')).toBeInTheDocument();
    expect(calls.save).toEqual([]);
    expect(calls.connect).toEqual([
      { profileId: 'trabalho', credentials: { xauthPassword: 'senha-nova' }, remember: true },
    ]);
  });

  it('a wrong password is not stored, and the error offers to edit again', async () => {
    const calls = mockBackend({ connectError: wrongPassword });
    render(<App />);
    await openEditor();
    await userEvent.type(screen.getByLabelText('Password'), 'senha-errada');
    await userEvent.click(saveAndConnect());

    expect(await screen.findByRole('alert')).toHaveTextContent('rejected the XAuth');
    expect(calls.save).toEqual([]);
    await userEvent.click(screen.getByRole('button', { name: 'Enter credentials' }));
    await screen.findByRole('dialog', { name: 'Edit credentials' });
    // Only the password has to be typed again; the old one is still there.
    expect(screen.getByLabelText('Password')).toHaveValue('');
    expect(screen.getByLabelText('Group PSK')).toHaveAttribute('placeholder', 'blank = keep');
    expect(saveAndConnect()).toBeEnabled();
  });

  it('a proposal error offers to connect again, not the credentials', async () => {
    mockBackend({
      connectError: {
        kind: 'negotiation',
        message: 'No common phase 1 proposal',
        details: [],
      },
    });
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Connect' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('phase 1 proposal');
    expect(screen.queryByRole('button', { name: 'Enter credentials' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Connect' })).toBeInTheDocument();
  });

  it('says so when saving fails, and keeps the dialog open', async () => {
    mockBackend({
      saveError: { kind: 'keyring', message: 'the keyring is locked', details: [] },
    });
    render(<App />);
    await openEditor();
    await userEvent.type(screen.getByLabelText('Password'), 'senha-nova');
    await userEvent.click(save());
    expect(await screen.findByRole('alert')).toHaveTextContent('the keyring is locked');
    expect(screen.getByLabelText('Password')).toHaveValue('senha-nova');
  });

  it('asks for what is missing before connecting, but saves a part of it', async () => {
    const calls = mockBackend({ status: { stored: ['psk'], maskedUser: null } });
    render(<App />);
    await openEditor();
    expect(screen.getAllByText('missing')).toHaveLength(2);
    await userEvent.type(screen.getByLabelText('Username'), 'usuario.exemplo');
    expect(saveAndConnect()).toBeDisabled();
    await userEvent.click(save());
    await waitFor(() =>
      expect(calls.save).toEqual([
        {
          profileId: 'trabalho',
          credentials: { xauthUser: 'usuario.exemplo' },
          askEveryTime: [],
        },
      ]),
    );
  });
});

describe('asking every time', () => {
  it('a marked field leaves the keyring, and what was typed in it is not stored', async () => {
    const calls = mockBackend();
    render(<App />);
    await openEditor();
    await userEvent.type(screen.getByLabelText('Password'), 'senha-nova');
    await userEvent.type(screen.getByLabelText('Group PSK'), 'psk-nova');
    await userEvent.click(askBox('password'));
    expect(screen.getByText(/for this connection only/)).toBeInTheDocument();
    await userEvent.click(save());
    await waitFor(() =>
      expect(calls.save).toEqual([
        {
          profileId: 'trabalho',
          credentials: { psk: 'psk-nova' },
          askEveryTime: ['xauthPassword'],
        },
      ]),
    );
  });

  it('"Save and connect" sets the choice first, without the typed values', async () => {
    const calls = mockBackend();
    render(<App />);
    await openEditor();
    await userEvent.click(askBox('psk'));
    // Not stored any more: it has to be typed to connect now.
    expect(saveAndConnect()).toBeDisabled();
    await userEvent.type(screen.getByLabelText('Group PSK'), 'psk-falsa');
    await userEvent.click(saveAndConnect());
    await waitFor(() => expect(calls.order).toEqual(['save', 'connect']));
    expect(calls.save[0]).toEqual({
      profileId: 'trabalho',
      credentials: {},
      askEveryTime: ['psk'],
    });
    expect(calls.connect[0]?.credentials).toEqual({ psk: 'psk-falsa' });
  });

  it('unmarking a field needs its value again to store it', async () => {
    const calls = mockBackend({
      status: { stored: ['psk', 'xauthUser'], askEveryTime: ['xauthPassword'] },
    });
    render(<App />);
    await openEditor();
    expect(askBox('password')).toBeChecked();
    await userEvent.click(askBox('password'));
    expect(screen.getByText('missing')).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Password'), 'senha-nova');
    await userEvent.click(save());
    await waitFor(() =>
      expect(calls.save[0]).toEqual({
        profileId: 'trabalho',
        credentials: { xauthPassword: 'senha-nova' },
        askEveryTime: [],
      }),
    );
  });

  it('connecting asks for the marked field only, and does not offer to remember it', async () => {
    const calls = mockBackend({
      status: { stored: ['psk', 'xauthUser'], askEveryTime: ['xauthPassword'] },
    });
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Connect' }));
    await screen.findByRole('dialog', { name: 'Credentials' });
    expect(screen.queryByLabelText('Group PSK')).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Remember in the system keyring')).not.toBeInTheDocument();
    expect(screen.getByText(/You chose to type this at every connection/)).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Password'), 'senha-falsa');
    await userEvent.click(screen.getByRole('button', { name: 'Connect' }));
    await waitFor(() =>
      expect(calls.connect).toEqual([
        {
          profileId: 'trabalho',
          credentials: { xauthPassword: 'senha-falsa' },
          remember: false,
        },
      ]),
    );
  });

  it('a one-time code is always asked: marked and locked', async () => {
    mockBackend({
      profiles: [{ ...work, otp: true }],
      status: { stored: ['psk', 'xauthUser'] },
    });
    render(<App />);
    await openEditor();
    expect(screen.getByLabelText('One-time code')).toBeInTheDocument();
    expect(askBox('password')).toBeChecked();
    expect(askBox('password')).toBeDisabled();
    expect(askBox('user')).toBeEnabled();
  });

  it('a token profile keeps its certificate and asks only for the PIN', async () => {
    const calls = mockBackend({
      status: {
        required: ['tokenCertificate', 'tokenPin'],
        stored: ['tokenCertificate'],
        maskedUser: null,
      },
    });
    render(<App />);
    await openEditor();
    expect(askBox('user')).toBeDisabled(); // the only box: the PIN's
    expect(save()).toBeDisabled();
    await userEvent.type(screen.getByLabelText('PIN of the smartcard or token'), '4321');
    await userEvent.click(saveAndConnect());
    await waitFor(() =>
      expect(calls.connect).toEqual([
        { profileId: 'trabalho', credentials: { tokenPin: '4321' }, remember: false },
      ]),
    );
  });

  it('without a keyring everything is asked: nothing to save or choose', async () => {
    mockBackend({ status: { stored: [], maskedUser: null, keyringAvailable: false } });
    render(<App />);
    await openEditor();
    expect(screen.queryByRole('checkbox', { name: 'Ask every time' })).not.toBeInTheDocument();
    expect(screen.getByText(/Keyring unavailable/)).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Username'), 'usuario.exemplo');
    expect(save()).toBeDisabled();
  });
});

describe('from the profiles', () => {
  const openFromProfiles = async (name: string) => {
    await userEvent.click(await screen.findByRole('button', { name: 'Profiles' }));
    await userEvent.click(await screen.findByRole('button', { name: `Credentials of ${name}` }));
    return screen.findByRole('dialog', { name: 'Edit credentials' });
  };

  it('opens the profile on the connection screen, selected', async () => {
    const calls = mockBackend({ profiles: [work, lab] });
    render(<App />);
    const dialog = await openFromProfiles('Laboratório');
    expect(within(dialog).getByText('Laboratório')).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Password'), 'senha-nova');
    await userEvent.click(saveAndConnect());
    await waitFor(() => expect(calls.connect[0]?.profileId).toBe('laboratorio'));
  });

  it('with another VPN active it only saves, and the screen stays on that VPN', async () => {
    const calls = mockBackend({ profiles: [work, lab], connected: true });
    render(<App />);
    await screen.findByText('Connected');
    await openFromProfiles('Laboratório');
    await userEvent.type(screen.getByLabelText('Password'), 'senha-nova');
    expect(saveAndConnect()).toBeDisabled();
    await userEvent.click(save());
    await waitFor(() => expect(calls.save[0]?.profileId).toBe('laboratorio'));
    expect(await screen.findByText('Connected')).toBeInTheDocument();
    expect(screen.getByText(/VPN do trabalho/, { selector: 'p' })).toBeInTheDocument();
    expect(calls.connect).toEqual([]);
  });
});
