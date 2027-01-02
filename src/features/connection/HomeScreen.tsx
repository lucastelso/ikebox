import {
  FileUp,
  KeyRound,
  LoaderCircle,
  Network,
  Shield,
  ShieldAlert,
  ShieldCheck,
  X,
} from 'lucide-react';
import { type ReactNode, useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import {
  type CredentialField,
  type CredentialsInput,
  type CredentialsStatus,
  commands,
  type ProfileSummary,
  type UiError,
} from '@/bindings';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { useT } from '@/i18n';
import { SetupBanner } from '../component/SetupBanner';
import { useComponent } from '../component/useComponent';
import { SecurityBadge } from '../profiles/SecurityBadge';
import { UpdateBanner } from '../settings/UpdateBanner';
import { HeroAction } from './ConnectButton';
import { CredentialsDialog } from './CredentialsDialog';
import type { Phase } from './connectionReducer';
import { ErrorBanner, isComponentError, isCredentialError } from './ErrorBanner';
import { LogPanel } from './LogPanel';
import { StatusDetails } from './StatusDetails';
import { useConnection } from './useConnection';
import { useProfiles } from './useProfiles';

interface DialogState {
  /** Not always the selected one: another VPN may be connected. */
  profile: ProfileSummary;
  /** To edit the credentials, or to type the missing ones and connect. */
  editing: boolean;
  fields: CredentialField[];
  status: CredentialsStatus;
}

/** Color of the top of the screen (see `.hero` in index.css). */
type Tone = 'idle' | 'busy' | 'ok' | 'bad';

function toneOf(phase: Phase, failed: boolean): Tone {
  if (phase === 'connected') return 'ok';
  if (phase === 'idle') return failed ? 'bad' : 'idle';
  return 'busy';
}

const TONE_ICON: Record<Tone, typeof Shield> = {
  idle: Shield,
  busy: LoaderCircle,
  ok: ShieldCheck,
  bad: ShieldAlert,
};

/** Main screen: the top colored by the state, the main action and the details. */
export function HomeScreen({
  onImport,
  editCredentialsOf = null,
  onEditOpened,
}: {
  onImport?: () => void;
  /** Opens with the credentials of this profile to edit (from Profiles). */
  editCredentialsOf?: string | null;
  onEditOpened?: () => void;
}) {
  const t = useT();
  const { list, error: listError, selected, select } = useProfiles();
  const { state, connect, disconnect, dismissError } = useConnection();
  const component = useComponent();
  const [dialog, setDialog] = useState<DialogState | null>(null);
  const [localError, setLocalError] = useState<UiError | null>(null);
  // Days until the client certificate of each profile expires, when it is 30
  // or fewer (ADR-0024); null otherwise.
  const [certDaysOf, setCertDaysOf] = useState<Record<string, number | null>>({});
  const checkCertificate = useCallback(async (profileId: string) => {
    const result = await commands.credentialsStatus(profileId);
    const cert = result.status === 'ok' ? result.data.clientCertificate : null;
    const days = cert && cert.daysLeft <= 30 ? cert.daysLeft : null;
    setCertDaysOf((all) => ({ ...all, [profileId]: days }));
  }, []);
  const selectedId = selected?.id;
  useEffect(() => {
    if (selectedId) void checkCertificate(selectedId);
  }, [selectedId, checkCertificate]);
  const certDays = selectedId === undefined ? null : (certDaysOf[selectedId] ?? null);

  const error = localError ?? state.error ?? listError;
  const phase = state.phase;
  const idle = phase === 'idle';
  const activeProfile = state.connection?.profileId;
  const noProfiles = list !== null && list.profiles.length === 0;
  const tone = toneOf(phase, error !== null);
  const offersCredentials = selected !== null && error !== null && isCredentialError(error);

  /** Opens the credentials to edit, without connecting. */
  const editCredentials = useCallback(async (profile: ProfileSummary) => {
    const status = await commands.credentialsStatus(profile.id);
    if (status.status === 'error') setLocalError(status.error);
    else setDialog({ profile, editing: true, fields: status.data.required, status: status.data });
  }, []);

  const requested = list?.profiles.find((p) => p.id === editCredentialsOf);
  useEffect(() => {
    if (!requested) return;
    onEditOpened?.();
    void (async () => {
      // With a VPN active, this screen stays on it.
      const active = await commands.status();
      if (active.status === 'ok' && active.data === null) select(requested.id);
      await editCredentials(requested);
    })();
  }, [requested, select, onEditOpened, editCredentials]);

  async function startConnect() {
    if (!selected) return;
    setLocalError(null);
    dismissError();
    const status = await commands.credentialsStatus(selected.id);
    if (status.status === 'error') {
      setLocalError(status.error);
      return;
    }
    const { required, stored } = status.data;
    const missing = required.filter((f) => !stored.includes(f));
    if (missing.length > 0) {
      setDialog({ profile: selected, editing: false, fields: missing, status: status.data });
      return;
    }
    await connect(selected.id, {}, false);
  }

  async function submitCredentials(
    profile: ProfileSummary,
    input: CredentialsInput,
    remember: boolean,
  ) {
    setDialog(null);
    dismiss();
    void checkCertificate(profile.id);
    await connect(profile.id, input, remember);
  }

  function credentialsSaved(profile: ProfileSummary) {
    setDialog(null);
    dismiss();
    void checkCertificate(profile.id);
    toast.success(t.credentials.saved);
  }

  function dismiss() {
    setLocalError(null);
    dismissError();
  }

  async function installComponent() {
    if (await component.install()) dismiss();
  }

  /** The log is the active connection's (or the chosen profile's, if it already dropped). */
  async function anonymizeLog(lines: string[]): Promise<string | null> {
    const profileId = activeProfile ?? selected?.id;
    if (!profileId) return null;
    const result = await commands.anonymizeLog(profileId, lines);
    return result.status === 'ok' ? result.data : null;
  }

  const profileName = selected?.name ?? activeProfile ?? '';
  const headline = tone === 'bad' ? t.phase.failed : t.phase.headline[phase];
  let subtitle: string;
  if (tone === 'bad') subtitle = t.phase.failedSubtitle;
  else if (noProfiles && idle) subtitle = t.home.importToConnect;
  else if (phase === 'connected') subtitle = t.phase.subtitle.connected(profileName);
  else if (phase === 'preparing' && state.step)
    subtitle = state.step + (state.building ? t.status.firstRun : '');
  else subtitle = t.phase.subtitle[phase];

  /** The one thing to do now, in the colored top. */
  function action(): ReactNode {
    if (phase === 'preparing' || phase === 'negotiating') {
      return (
        <HeroAction
          label={t.phase.action[phase]}
          solid={false}
          icon={<X aria-hidden />}
          onClick={() => void disconnect()}
        />
      );
    }
    if (phase === 'connected' || phase === 'reconnecting') {
      return (
        <HeroAction label={t.phase.action[phase]} solid={false} onClick={() => void disconnect()} />
      );
    }
    if (phase === 'disconnecting') {
      return (
        <HeroAction
          label={t.phase.action.disconnecting}
          solid={false}
          busy
          disabled
          onClick={() => {}}
        />
      );
    }
    if (offersCredentials) {
      return (
        <HeroAction
          label={t.error.enterCredentials}
          solid
          icon={<KeyRound aria-hidden />}
          onClick={() => selected && void editCredentials(selected)}
        />
      );
    }
    if (error && isComponentError(error) && component.info?.canInstall) {
      const installing = component.busy === 'install';
      const label = installing
        ? t.error.installing
        : error.kind === 'componentOutdated'
          ? t.error.updateComponent
          : t.error.installComponent;
      return (
        <HeroAction
          label={label}
          solid
          busy={installing}
          disabled={installing}
          onClick={() => void installComponent()}
        />
      );
    }
    if (noProfiles) return null;
    return (
      <HeroAction
        label={t.phase.action.idle}
        solid
        disabled={!selected}
        onClick={() => void startConnect()}
      />
    );
  }

  const ToneIcon = TONE_ICON[tone];
  const setupNeeded =
    idle && component.info?.canInstall === true && component.info.state !== 'ready';
  const numbered = setupNeeded && noProfiles;

  return (
    <div className="flex w-full flex-col">
      <section
        className="hero rounded-b-[28px] px-5 pb-6 pt-4"
        data-state={tone}
        aria-labelledby="connection-state"
      >
        <div className="mx-auto flex max-w-md flex-col gap-4">
          <div className="flex items-center gap-2">
            <img src="/logo.svg" alt="" className="size-6" />
            <span className="text-sm font-bold">Ikebox</span>
            {!noProfiles && (
              <div className="ml-auto min-w-0 max-w-[62%]">
                <Select value={selected?.id ?? ''} onValueChange={select} disabled={!idle || !list}>
                  <SelectTrigger
                    aria-label={t.home.profileSelect}
                    className="h-9 rounded-full border-0 bg-white/15 text-white focus-visible:ring-white disabled:opacity-80 [&_svg]:text-white"
                  >
                    <span className="flex min-w-0 items-center gap-1.5">
                      <Network className="size-4 shrink-0" aria-hidden />
                      <SelectValue placeholder={t.home.chooseProfile} />
                    </span>
                  </SelectTrigger>
                  <SelectContent>
                    {list?.profiles.map((p) => (
                      <SelectItem key={p.id} value={p.id}>
                        {p.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
            )}
          </div>

          <div className="flex items-center gap-4" aria-live="polite">
            <div className="grid size-16 shrink-0 place-items-center rounded-[20px] bg-white/15">
              <ToneIcon
                className={tone === 'busy' ? 'size-8 animate-spin' : 'size-8'}
                aria-hidden
              />
            </div>
            <div className="min-w-0">
              <h1
                id="connection-state"
                className="text-[26px] font-extrabold leading-tight tracking-tight"
              >
                {headline}
              </h1>
              <p className="text-sm text-white/85">{subtitle}</p>
              {selected && selected.security !== 'good' && (
                <SecurityBadge level={selected.security} onHero className="mt-1.5" />
              )}
              {certDays !== null && (
                <p className="mt-1.5 w-fit rounded-full bg-white/15 px-2 py-0.5 text-xs font-semibold">
                  {certDays < 0 ? t.home.certExpired : t.home.certExpires(certDays)}
                </p>
              )}
            </div>
          </div>

          <div className="flex gap-2">
            {action()}
            {idle && selected && !offersCredentials && (
              <button
                type="button"
                onClick={() => void editCredentials(selected)}
                aria-label={t.credentials.edit}
                title={t.credentials.edit}
                className="grid size-12 shrink-0 place-items-center rounded-2xl bg-white/15 text-white outline-none transition-colors hover:bg-white/25 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white"
              >
                <KeyRound className="size-5" aria-hidden />
              </button>
            )}
          </div>
        </div>
      </section>

      <div className="mx-auto flex w-full max-w-md flex-col gap-3 p-5">
        <UpdateBanner />
        {setupNeeded && component.info && (
          <SetupBanner
            info={component.info}
            busy={component.busy === 'install'}
            onInstall={() => void installComponent()}
            step={numbered ? 1 : undefined}
          />
        )}

        {noProfiles && (
          <Card className="w-full">
            <CardHeader>
              {numbered && (
                <p className="text-xs font-semibold text-muted-foreground">{t.home.step(2)}</p>
              )}
              <CardTitle className="flex items-center gap-2">
                <FileUp className="size-5 text-primary" aria-hidden />
                {t.home.noProfilesTitle}
              </CardTitle>
              <CardDescription>{t.home.noProfilesBody}</CardDescription>
            </CardHeader>
            <CardContent>
              <Button onClick={onImport}>
                <FileUp />
                {t.home.importProfile}
              </Button>
            </CardContent>
          </Card>
        )}

        {error && <ErrorBanner error={error} onDismiss={dismiss} />}

        {state.connection && (phase === 'connected' || phase === 'reconnecting') && (
          <StatusDetails connection={state.connection} />
        )}

        {!idle && activeProfile && activeProfile !== selected?.id && (
          <p className="text-xs text-muted-foreground">{t.home.activeProfile(activeProfile)}</p>
        )}

        {!noProfiles && <LogPanel lines={state.logs} anonymize={anonymizeLog} />}
      </div>

      {dialog && (
        <CredentialsDialog
          open
          onOpenChange={(open) => !open && setDialog(null)}
          profileId={dialog.profile.id}
          profileName={dialog.profile.name}
          fields={dialog.fields}
          status={dialog.status}
          groupPsk={dialog.profile.usesXauth}
          otp={dialog.profile.otp}
          canConnect={idle}
          onSubmit={(input, remember) => void submitCredentials(dialog.profile, input, remember)}
          onSaved={dialog.editing ? () => credentialsSaved(dialog.profile) : undefined}
        />
      )}
    </div>
  );
}
