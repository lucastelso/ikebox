//! Connection failure diagnosis from the charon log.
//!
//! The signatures were captured from strongSwan 5.8.2 against the test
//! gateway, causing each failure on purpose (see docs/development-log.md):
//!
//! | Failure                   | Line                                               |
//! |---------------------------|----------------------------------------------------|
//! | PSK/group id              | `calculated HASH does not match HASH payload`      |
//! | XAuth username/password   | `XAuth authentication of '…' (myself) failed`      |
//! | IKE proposals             | `received NO_PROPOSAL_CHOSEN` before the IKE_SA    |
//! | ESP/PFS proposals         | `received NO_PROPOSAL_CHOSEN` after the IKE_SA     |
//! | Gateway unreachable       | `retransmit … of request` + `not established after`|
//!
//! A gateway may also go silent instead of refusing the username or password
//! (6.1.0, a test gateway behind `tests/modes/silent_gateway.py`): the last
//! lines are `generating TRANSACTION response … [ HASH CPRP(X_USER X_PWD) ]`
//! and the packet going out, and no `XAuth authentication of` ever comes.
//!
//! IKEv2 lines from strongSwan 6.1.0 against the mode test gateways
//! (`npm run test:modes`, phase 6):
//!
//! | Failure                   | Line                                               |
//! |---------------------------|----------------------------------------------------|
//! | PSK or gateway identity   | `received AUTHENTICATION_FAILED notify error`      |
//! | IKE proposals             | `received NO_PROPOSAL_CHOSEN notify error`         |
//! | ESP proposals             | `received NO_PROPOSAL_CHOSEN notify, no CHILD_SA built` (after the IKE_SA) |
//! | Networks                  | `received TS_UNACCEPTABLE notify, no CHILD_SA built` |
//! | Virtual IP required       | `received FAILED_CP_REQUIRED notify, no CHILD_SA built` |
//!
//! IKEv1 main mode with a wrong PSK: the gateway's answers are encrypted with
//! a key derived from its PSK, so they do not decrypt (`invalid HASH_V1
//! payload length, decryption failed?`, `could not decrypt payloads`) and the
//! client retransmits until it gives up. Without this rule it looked like an
//! unreachable gateway.
//!
//! IKEv2 + EAP-MSCHAPv2 (6.1.0, phase 8):
//!
//! | Failure                    | Line                                              |
//! |----------------------------|---------------------------------------------------|
//! | Username/password          | `EAP-MS-CHAPv2 failed with error ERROR_AUTHENTICATION_FAILURE` |
//! | Gateway certificate        | `no issuer certificate found for` / `no trusted RSA public key found for` |
//! | Gateway name (`remote.id`) | `received AUTHENTICATION_FAILED notify error`, before any EAP (a strongSwan gateway refuses an IDr that is not its own) |
//!
//! Your certificate (6.1.0, phase 9): a gateway that does not trust the
//! client's certificate answers `received AUTHENTICATION_FAILED notify
//! error` right after the client signed with it.
//!
//! A gateway that rejects the identity the profile expects from it
//! (`auth.remote_id`) answers with the same AUTHENTICATION_FAILED as a wrong
//! PSK: the message names both.

use std::fmt;

/// Likely cause of a connection failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// Wrong PSK or wrong group id (local identity).
    PskOrGroupId,
    /// Wrong XAuth username or password.
    XauthCredentials,
    /// The gateway got the XAuth username and password and never said whether
    /// it accepts them: some just go silent instead of refusing them.
    XauthNoReply,
    /// No IKE proposal (phase 1) accepted by the gateway.
    IkeProposals,
    /// No ESP proposal (phase 2) accepted: algorithms or DH group (PFS).
    EspProposals,
    /// Networks (traffic selectors) refused by the gateway.
    TrafficSelectors,
    /// The gateway requires the client to ask for a virtual IP (IKEv2).
    VirtualIpRequired,
    /// Wrong EAP username or password.
    EapCredentials,
    /// The gateway's certificate could not be checked (CA, name or key).
    GatewayCertificate,
    /// In an EAP profile, the gateway refused before the password: the name asked
    /// of it (`auth.remote.id`) is not its own.
    GatewayName,
    /// In a profile with a client certificate, the gateway did not accept it.
    ClientCertificateRejected,
    /// The gateway did not answer.
    Unreachable,
    /// Unidentified cause (see the log).
    Unknown,
}

impl FailureKind {
    /// Is it fixed by entering a credential again (PSK, username or
    /// password)? The app then offers to edit them.
    #[must_use]
    pub fn is_credential(self) -> bool {
        matches!(
            self,
            Self::PskOrGroupId | Self::XauthCredentials | Self::XauthNoReply | Self::EapCredentials
        )
    }
}

impl fmt::Display for FailureKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::PskOrGroupId => crate::tr!(
                "the gateway rejected phase 1 authentication: check the PSK and the \
                 identities (auth.local_id, the group id: on FortiGate/Cisco it is usually \
                 keyid:<group-name>; and auth.remote_id, if the profile has one)",
                "o gateway recusou a autenticação da fase 1: confira a PSK e as identidades \
                 (auth.local_id, o id do grupo: em FortiGate/Cisco costuma ser \
                 keyid:<nome-do-grupo>; e auth.remote_id, se o perfil tiver)"
            ),
            Self::XauthCredentials => crate::tr!(
                "wrong XAuth username or password",
                "usuário ou senha XAuth incorretos"
            ),
            Self::XauthNoReply => crate::tr!(
                "the gateway got the XAuth username and password but did not confirm them: \
                 this usually means a wrong or expired password; check it before trying \
                 again, as repeated attempts may lock the account",
                "o gateway recebeu o usuário e a senha XAuth, mas não os confirmou: isso \
                 costuma ser senha errada ou vencida; confira antes de tentar de novo, \
                 porque insistir pode bloquear a conta"
            ),
            Self::IkeProposals => crate::tr!(
                "the gateway accepted none of the phase 1 proposals (ike.proposals: \
                 encryption, integrity and DH group)",
                "o gateway não aceitou nenhuma proposta da fase 1 (ike.proposals: \
                 criptografia, integridade e grupo DH)"
            ),
            Self::EspProposals => crate::tr!(
                "phase 1 worked, but the gateway accepted none of the phase 2 proposals \
                 (child.esp_proposals: algorithms and DH/PFS group)",
                "a fase 1 funcionou, mas o gateway não aceitou nenhuma proposta da fase 2 \
                 (child.esp_proposals: algoritmos e grupo DH/PFS)"
            ),
            Self::TrafficSelectors => crate::tr!(
                "the gateway rejected the requested networks (child.remote_ts/local_ts)",
                "o gateway recusou as redes pedidas (child.remote_ts/local_ts)"
            ),
            Self::VirtualIpRequired => crate::tr!(
                "phase 1 worked, but the gateway requires the client to ask for a virtual \
                 IP: turn on network.request_vip",
                "a fase 1 funcionou, mas o gateway exige que o cliente peça um IP virtual: \
                 ligue network.request_vip"
            ),
            Self::EapCredentials => crate::tr!(
                "wrong username or password (EAP)",
                "usuário ou senha incorretos (EAP)"
            ),
            Self::GatewayCertificate => crate::tr!(
                "the gateway's certificate could not be verified: it must be issued by the CA \
                 in the profile and carry the gateway's name (auth.remote.ca, auth.remote.id), \
                 with an RSA, ECDSA or Ed25519 key",
                "o certificado do gateway não pôde ser conferido: ele deve ser emitido pela CA \
                 do perfil e trazer o nome do gateway (auth.remote.ca, auth.remote.id), com \
                 chave RSA, ECDSA ou Ed25519"
            ),
            Self::GatewayName => crate::tr!(
                "the gateway refused the connection before the password: check the gateway's \
                 name (auth.remote.id), which must be the one in its certificate",
                "o gateway recusou a conexão antes da senha: confira o nome do gateway \
                 (auth.remote.id), que deve ser o do certificado dele"
            ),
            Self::ClientCertificateRejected => crate::tr!(
                "the gateway did not accept your certificate: check that it is the one for \
                 this VPN and still valid, or ask the gateway administrator whether it trusts \
                 the CA that issued it; also check the gateway's name (auth.remote.id)",
                "o gateway não aceitou o seu certificado: confira se é o desta VPN e se ainda \
                 vale, ou pergunte ao administrador do gateway se ele confia na CA que o \
                 emitiu; confira também o nome do gateway (auth.remote.id)"
            ),
            Self::Unreachable => crate::tr!(
                "the gateway did not answer: check the address, your network and whether \
                 UDP 500/4500 is blocked (firewall/NAT)",
                "o gateway não respondeu: confira o endereço, a sua rede e se UDP 500/4500 \
                 não está bloqueado (firewall/NAT)"
            ),
            Self::Unknown => crate::tr!(
                "the negotiation failed; see the log for details",
                "a negociação falhou; veja o log para detalhes"
            ),
        })
    }
}

/// How the profile authenticates the person: changes the meaning of an
/// AUTHENTICATION_FAILED before the IKE_SA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileAuth {
    /// PSK (with or without XAuth): the PSK or the group id.
    Psk,
    /// EAP: the gateway's name.
    Eap,
    /// Client certificate: the gateway did not accept it.
    Certificate,
}

impl ProfileAuth {
    /// The profile's method.
    #[must_use]
    pub fn of(profile: &crate::profiles::Profile) -> Self {
        if profile.auth.uses_eap() {
            Self::Eap
        } else if profile.auth.uses_client_certificate() {
            Self::Certificate
        } else {
            Self::Psk
        }
    }
}

/// Infers the likely cause from the log lines of the attempt.
#[must_use]
pub fn diagnose<S: AsRef<str>>(lines: &[S], auth: ProfileAuth) -> FailureKind {
    let mut ike_established = false;
    let mut retransmits = false;
    let mut timed_out = false;
    let mut xauth_pending = false;
    for line in lines.iter().map(AsRef::as_ref) {
        if line.contains("IKE_SA") && line.contains("established between") {
            ike_established = true;
        }
        if line.contains("XAuth authentication of") {
            if line.contains("failed") {
                return FailureKind::XauthCredentials;
            }
            xauth_pending = false;
        }
        // The username and password went out; the gateway's verdict is next.
        if line.contains("generating TRANSACTION response") && line.contains("CPRP(X_") {
            xauth_pending = true;
        }
        if line.contains("EAP-MS-CHAPv2 failed")
            || (line.contains("EAP method") && line.contains("failed"))
        {
            return FailureKind::EapCredentials;
        }
        if line.contains("no issuer certificate found")
            || (line.contains("no trusted") && line.contains("public key found"))
            || line.contains("constraint check failed")
        {
            return FailureKind::GatewayCertificate;
        }
        if !ike_established && line.contains("AUTHENTICATION_FAILED") {
            match auth {
                ProfileAuth::Eap => return FailureKind::GatewayName,
                ProfileAuth::Certificate => return FailureKind::ClientCertificateRejected,
                ProfileAuth::Psk => {}
            }
        }
        if line.contains("HASH does not match")
            || line.contains("decryption failed")
            || line.contains("could not decrypt payloads")
            || (!ike_established && line.contains("AUTHENTICATION_FAILED"))
        {
            return FailureKind::PskOrGroupId;
        }
        if line.contains("NO_PROPOSAL_CHOSEN") {
            return if ike_established {
                FailureKind::EspProposals
            } else {
                FailureKind::IkeProposals
            };
        }
        if line.contains("FAILED_CP_REQUIRED") {
            return FailureKind::VirtualIpRequired;
        }
        if line.contains("INVALID_ID_INFORMATION") || line.contains("TS_UNACCEPTABLE") {
            return FailureKind::TrafficSelectors;
        }
        if line.contains("retransmit") && line.contains("of request") {
            retransmits = true;
        }
        if line.contains("not established after") || line.contains("giving up after") {
            timed_out = true;
        }
    }
    // No other line tells this case apart: while it waits for the verdict
    // charon has nothing to retransmit, and the log just stops.
    if !ike_established && xauth_pending {
        FailureKind::XauthNoReply
    } else if !ike_established && (retransmits || timed_out) {
        FailureKind::Unreachable
    } else {
        FailureKind::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real lines from charon 5.8.2 (test gateway, test identities).
    const PSK_ERRADA: &[&str] = &[
        "initiating Aggressive Mode IKE_SA teste[1] to 172.19.0.2",
        "selected proposal: IKE:AES_CBC_256/HMAC_SHA1_96/PRF_HMAC_SHA1/MODP_1024",
        "calculated HASH does not match HASH payload",
        "establishing CHILD_SA 'rede-teste' failed",
    ];
    const SENHA_ERRADA: &[&str] = &[
        "initiating Aggressive Mode IKE_SA teste[2] to 172.19.0.2",
        "remote host is behind NAT",
        "XAuth authentication of 'usuario.teste' (myself) failed",
        "establishing CHILD_SA 'rede-teste' failed",
    ];
    const PROPOSTA_IKE: &[&str] = &[
        "initiating Aggressive Mode IKE_SA teste[3] to 172.19.0.2",
        "received NO_PROPOSAL_CHOSEN error notify",
        "establishing CHILD_SA 'rede-teste' failed",
    ];
    const PROPOSTA_ESP: &[&str] = &[
        "XAuth authentication of 'usuario.teste' (myself) successful",
        "IKE_SA teste[4] established between 172.19.0.3[grupo-teste]...172.19.0.2[gw.ikebox.test]",
        "installing new virtual IP 198.51.100.10",
        "received NO_PROPOSAL_CHOSEN error notify",
        "establishing CHILD_SA 'rede-teste' failed",
    ];
    const INALCANCAVEL: &[&str] = &[
        "initiating Aggressive Mode IKE_SA teste[5] to 192.0.2.250",
        "retransmit 1 of request message ID 0, seq 1",
        "retransmit 2 of request message ID 0, seq 1",
        "establishing CHILD_SA 'rede-teste' not established after 25000ms",
    ];

    // Real lines from charon 6.1.0: the gateway never answers the XAuth reply.
    const XAUTH_SEM_RESPOSTA: &[&str] = &[
        "initiating Aggressive Mode IKE_SA v1-aggr-silent-xauth[1] to 172.17.0.12",
        "generating AGGRESSIVE request 0 [ SA KE No ID V V V V V ]",
        "parsed AGGRESSIVE response 0 [ SA KE No ID V V V V NAT-D NAT-D HASH ]",
        "received XAuth vendor ID",
        "generating AGGRESSIVE request 0 [ HASH NAT-D NAT-D ]",
        "parsed TRANSACTION request 4148215866 [ HASH CPRQ(X_USER X_PWD) ]",
        "generating TRANSACTION response 4148215866 [ HASH CPRP(X_USER X_PWD) ]",
        "sending packet: from 172.17.0.13[4500] to 172.17.0.12[4500] (92 bytes)",
    ];

    // Real lines from charon 6.1.0 in IKEv2 (the modes' test gateways).
    const V2_PSK_ERRADA: &[&str] = &[
        "initiating IKE_SA v2-bad-psk[1] to 172.19.0.5",
        "selected proposal: IKE:AES_GCM_16_256/PRF_HMAC_SHA2_256/CURVE_25519",
        "authentication of '172.19.0.6' (myself) with pre-shared key",
        "establishing CHILD_SA rede{1}",
        "received AUTHENTICATION_FAILED notify error",
    ];
    const V2_PROPOSTA_IKE: &[&str] = &[
        "initiating IKE_SA v2-bad-ike[1] to 172.19.0.5",
        "received NO_PROPOSAL_CHOSEN notify error",
    ];
    const V2_PROPOSTA_ESP: &[&str] = &[
        "authentication of 'gw.ikebox.test' with pre-shared key successful",
        "installing new virtual IP 198.51.100.10",
        "IKE_SA v2-bad-esp[1] established between 172.19.0.6[172.19.0.6]...172.19.0.5[gw.ikebox.test]",
        "received NO_PROPOSAL_CHOSEN notify, no CHILD_SA built",
        "failed to establish CHILD_SA, keeping IKE_SA",
    ];
    const V2_SEM_VIP: &[&str] = &[
        "IKE_SA v2-psk-novip[1] established between 172.19.0.6[172.19.0.6]...172.19.0.5[gw***st]",
        "received FAILED_CP_REQUIRED notify, no CHILD_SA built",
        "failed to establish CHILD_SA, keeping IKE_SA",
    ];
    const V2_REDES: &[&str] = &[
        "IKE_SA v2-bad-ts[1] established between 172.19.0.6[172.19.0.6]...172.19.0.5[gw.ikebox.test]",
        "received TS_UNACCEPTABLE notify, no CHILD_SA built",
    ];

    // IKEv1 main mode with a wrong PSK (6.1.0): the responses do not decrypt.
    const V1_PRINCIPAL_PSK_ERRADA: &[&str] = &[
        "initiating Main Mode IKE_SA v1-main-bad-psk[1] to 172.19.0.3",
        "generating ID_PROT request 0 [ ID HASH ]",
        "invalid HASH_V1 payload length, decryption failed?",
        "message parsing failed",
        "could not decrypt payloads",
        "sending retransmit 1 of request message ID 0, seq 3",
        "giving up after 5 retransmits",
    ];

    // IKEv2 + EAP-MSCHAPv2, 6.1.0 (identities masked as in the log).
    const EAP_SENHA_ERRADA: &[&str] = &[
        "authentication of 'gw***st' with RSA_EMSA_PKCS1_SHA2_256 successful",
        "server requested EAP_IDENTITY (id 0x00), sending 'us***te'",
        "server requested EAP_MSCHAPV2 authentication (id 0xC8)",
        "EAP-MS-CHAPv2 failed with error ERROR_AUTHENTICATION_FAILURE: '(***'",
        "received AUTHENTICATION_FAILED notify error",
    ];
    const EAP_OUTRA_CA: &[&str] = &[
        "received end entity cert \"O=Example, CN=gw***st\"",
        "  using certificate \"O=Example, CN=gw***st\"",
        "no issuer certificate found for \"O=Example, CN=gw***st\"",
        "  issuer is \"O=***CA\"",
        "no trusted RSA public key found for 'gw***st'",
    ];
    const EAP_NOME_ERRADO: &[&str] = &[
        "sending cert request for \"O=***CA\"",
        "no IDi configured, default to IP address 172.19.0.7",
        "establishing CHILD_SA rede{1}",
        "received AUTHENTICATION_FAILED notify error",
    ];

    // Client certificate from another CA, 6.1.0 (names masked).
    const CERT_RECUSADO: &[&str] = &[
        "authentication of 'O=Ex***rg, CN=Ma***te' (myself) with RSA_EMSA_PKCS1_SHA2_256 successful",
        "sending end entity cert \"O=Ex***rg, CN=Ma***te\"",
        "establishing CHILD_SA rede{1}",
        "received AUTHENTICATION_FAILED notify error",
    ];

    #[test]
    fn diagnoses_a_rejected_client_certificate() {
        assert_eq!(
            diagnose(CERT_RECUSADO, ProfileAuth::Certificate),
            FailureKind::ClientCertificateRejected
        );
    }

    #[test]
    fn diagnoses_real_eap_failures() {
        assert_eq!(
            diagnose(EAP_SENHA_ERRADA, ProfileAuth::Eap),
            FailureKind::EapCredentials
        );
        assert_eq!(
            diagnose(EAP_OUTRA_CA, ProfileAuth::Eap),
            FailureKind::GatewayCertificate
        );
        assert_eq!(
            diagnose(EAP_NOME_ERRADO, ProfileAuth::Eap),
            FailureKind::GatewayName
        );
        // The same line in a PSK profile is still about the PSK.
        assert_eq!(
            diagnose(EAP_NOME_ERRADO, ProfileAuth::Psk),
            FailureKind::PskOrGroupId
        );
    }

    #[test]
    fn diagnoses_real_failures_of_the_mode_tests() {
        assert_eq!(
            diagnose(V1_PRINCIPAL_PSK_ERRADA, ProfileAuth::Psk),
            FailureKind::PskOrGroupId
        );
        assert_eq!(
            diagnose(V2_PSK_ERRADA, ProfileAuth::Psk),
            FailureKind::PskOrGroupId
        );
        assert_eq!(
            diagnose(V2_PROPOSTA_IKE, ProfileAuth::Psk),
            FailureKind::IkeProposals
        );
        assert_eq!(
            diagnose(V2_PROPOSTA_ESP, ProfileAuth::Psk),
            FailureKind::EspProposals
        );
        assert_eq!(
            diagnose(V2_SEM_VIP, ProfileAuth::Psk),
            FailureKind::VirtualIpRequired
        );
        assert_eq!(
            diagnose(V2_REDES, ProfileAuth::Psk),
            FailureKind::TrafficSelectors
        );
    }

    #[test]
    fn diagnoses_real_failures() {
        assert_eq!(
            diagnose(PSK_ERRADA, ProfileAuth::Psk),
            FailureKind::PskOrGroupId
        );
        assert_eq!(
            diagnose(SENHA_ERRADA, ProfileAuth::Psk),
            FailureKind::XauthCredentials
        );
        assert_eq!(
            diagnose(PROPOSTA_IKE, ProfileAuth::Psk),
            FailureKind::IkeProposals
        );
        assert_eq!(
            diagnose(PROPOSTA_ESP, ProfileAuth::Psk),
            FailureKind::EspProposals
        );
        assert_eq!(
            diagnose(INALCANCAVEL, ProfileAuth::Psk),
            FailureKind::Unreachable
        );
    }

    #[test]
    fn a_gateway_silent_after_the_password_is_not_unreachable() {
        assert_eq!(
            diagnose(XAUTH_SEM_RESPOSTA, ProfileAuth::Psk),
            FailureKind::XauthNoReply
        );
        // The same start, but the verdict came and something else failed.
        let accepted = [XAUTH_SEM_RESPOSTA, PROPOSTA_ESP].concat();
        assert_eq!(
            diagnose(&accepted, ProfileAuth::Psk),
            FailureKind::EspProposals
        );
        let refused = [XAUTH_SEM_RESPOSTA, SENHA_ERRADA].concat();
        assert_eq!(
            diagnose(&refused, ProfileAuth::Psk),
            FailureKind::XauthCredentials
        );
        assert!(FailureKind::XauthNoReply.is_credential());
        assert!(!FailureKind::Unreachable.is_credential());
    }

    #[test]
    fn other_cases() {
        assert_eq!(
            diagnose(
                &["received AUTHENTICATION_FAILED error notify"],
                ProfileAuth::Psk
            ),
            FailureKind::PskOrGroupId
        );
        assert_eq!(
            diagnose(
                &["received INVALID_ID_INFORMATION error notify"],
                ProfileAuth::Psk
            ),
            FailureKind::TrafficSelectors
        );
        assert_eq!(
            diagnose::<&str>(&[], ProfileAuth::Psk),
            FailureKind::Unknown
        );
        assert_eq!(
            diagnose(&["algo inesperado"], ProfileAuth::Psk),
            FailureKind::Unknown
        );
    }
}
