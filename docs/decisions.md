# Decision log

Newest last. Each entry: decision, reason, alternatives, status. Entries marked **needs owner decision** touch
[design.md](design.md) and wait for approval (stop point 3); the protocol draft follows the proposed option
until then.

Sources checked on 2026-11-17 are linked inline; "not verified" means no official source was found.

---

## D1 — Repository layout and toolchain (Phase 0a)

Cargo workspace at the root with `core/` as the only member for now; `desktop/` (Tauri) and `mobile/`
(Expo + native targets) are added in Phases 0b–3. Rust edition 2024; MSRV 1.87 (required by `hpke` 0.15).
Local checks in `scripts/ci.sh` (fmt, clippy `-D warnings`, tests).

## D2 — Cryptography crates

| Need | Crate | Status of the crate |
|---|---|---|
| HPKE (RFC 9180) | `hpke` 0.15 (rozbb/rust-hpke), pure Rust | Maintained. **Not audited**: README says "nobody has performed a paid audit of this crate"; Cloudflare did an internal, non-formal review of v0.8. [README](https://github.com/rozbb/rust-hpke) |
| Ed25519 | `ed25519-dalek` 3.0 | Maintained (3.0.0 released 2026-07-06). The dalek libraries had one external audit (Quarkslab, 2019, mainly curve25519-dalek). [Quarkslab](https://blog.quarkslab.com/security-audit-of-dalek-libraries.html) |
| X25519 | `x25519-dalek` 3.0 (through `hpke`) | as above; RUSTSEC-2024-0344 (timing) is fixed in the curve25519-dalek version in use |
| SHA-256, ChaCha20-Poly1305 | RustCrypto `sha2`, `chacha20poly1305` (through `hpke`) | maintained, widely used |

Mitigation for the unaudited HPKE crate: the official RFC 9180 test vectors for our exact suite and modes
(auth, auth_psk) run in CI ([core/tests/rfc9180.rs](../core/tests/rfc9180.rs)), seal and open, byte for byte.

Alternative: `hpke-rs` 0.8 (Cryspen, part of libcrux). Its libcrux backend is formally verified but has limited
suite support; there is no audit statement either, and its deterministic-test feature is not in the 0.8 release.
[hpke-rs](https://github.com/cryspen/hpke-rs).

**Decided 2026-11-19 (owner):** keep `hpke` with the RFC 9180 vectors in CI.

## D3 — Separate Ed25519 and X25519 keys

Two independent key pairs per device instead of converting one Ed25519 key to X25519. No key reuse across
algorithms, and each library uses its keys as intended. Cost: 32 more public-key bytes per member.

## D4 — Pairing uses HPKE mode_auth_psk, not a PAKE

The QR carries a 256-bit code, which meets RFC 9180's "at least 32 bytes of entropy" for a PSK (§5.1.2). A
PAKE only adds value for low-entropy secrets. mode_auth_psk gives mutual authentication with the library we
already use and test against RFC vectors. Full reasoning: [protocol.md §4.3](protocol.md#43-why-psk-and-not-pake).

## D5 — Envelope streaming through the HPKE context sequence

Records are sealed with consecutive uses of one HPKE context (nonce = base_nonce XOR seq, RFC 9180 §5.2), and the
AAD carries transfer id, record index and record type (design §6). This is the standard HPKE multi-message
use, not a custom nonce scheme. Default chunk 64 KiB; receivers accept 64 B–1 MiB so test vectors stay small.
The final record has its own type, so truncation and extension are detected. Memory use is two chunks.

## D6 — Group state = signed membership list + self-signed device records

Design §5 lists addresses and the Expo token as part of the group list. Addresses change with DHCP and the token
can rotate; putting them in the versioned list would create a new version (and potential fork) for every IP
change. They therefore live in per-device records, signed by the device itself with their own sequence number,
and travel with the list. Membership (keys, name, platform) stays in the versioned, member-signed list. The
group state as a whole is still versioned and signed — technical detail inside the design decision.

## D7 — Upload authentication without a round trip — **approved 2026-11-19**

Design §6 says every endpoint, including upload, authenticates with challenge-response. An iOS background upload
is created by the share extension, which exits right away; the system may start or restart it later, and the
request headers are fixed when the task is created. Apple's guidance for background sessions is to obtain a
token in the foreground and send it as a header, and to avoid authentication challenges in the background
(Apple DTS, [forum thread 28713](https://developer.apple.com/forums/thread/28713) — a forum answer, not API
documentation).

Proposal: interactive endpoints keep a listener-issued challenge; `/v1/inbox` signs the request with the
envelope's `transfer_id` as nonce, plus timestamp, target listener and length ([protocol.md §7.2](protocol.md#72-signed-requests-caller-proves-identity)).
Replays are harmless because the recipient's seen-cache answers with the stored receipt and applies nothing twice.
A bare device id is still never accepted.

Alternative kept open: the extension fetches a challenge just before creating the task (works only when the
target is online at share time; retries created later by the app would fetch again). Phase 0b measures how
late background uploads actually start.

## D8 — Do not rely on the background upload response body

Apple documents nothing about delivering the response body of a background upload task, and developers report not
receiving it ([forum thread 756283](https://developer.apple.com/forums/thread/756283)). The iPhone uses only the
HTTP status and fetches the receipt with `GET /v1/receipts/{transfer_id}`.

## D9 — Signed objects carry their exact bytes

Signatures cover the exact JSON body bytes, carried as base64url next to the signature. No canonical JSON, so no
canonicalization bugs between implementations.

## D10 — Default port 52525

Inside the IANA dynamic range, not LocalSend's 53317, so both apps can run side by side. Fallback 52525–52534.

## D11 — iOS Info.plist keys go into the containing app

`NSLocalNetworkUsageDescription` and `NSBonjourServices` belong in the app's Info.plist, not the share
extension's ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)).
Outgoing TCP to a LAN address triggers the Local Network prompt; the multicast entitlement is not needed for
Bonjour through the Network framework (same source).

## D12 — Android 17 local network permission

Apps that target Android 17 (API 37) need the runtime permission `ACCESS_LOCAL_NETWORK` (nearby-devices group)
for any LAN TCP/UDP/mDNS, incoming included; apps targeting API 36 or lower keep implicit access
([docs](https://developer.android.com/privacy-and-security/local-network-permission)). Onboarding asks for it and
the diagnostics report it as `local_network_denied`. This fits design §3 ("Local Network permission not granted").

## D13 — Android platform facts confirmed for the service design

`specialUse` needs `FOREGROUND_SERVICE_SPECIAL_USE` and the `PROPERTY_SPECIAL_USE_FGS_SUBTYPE` property; review
applies only to Play submissions ([FGS types](https://developer.android.com/develop/background-work/services/fgs/service-types)).
Android 15 forbids starting `dataSync` (and camera, mediaPlayback, phoneCall, mediaProjection, microphone) FGS from
`BOOT_COMPLETED`; `specialUse` is not on the list ([Android 15 changes](https://developer.android.com/about/versions/15/behavior-changes-15)).
Battery-optimization exemption also allows starting the FGS from the background. **Background clipboard write:
not documented** (docs are silent); worked on a Samsung S22 / Android 16 on 2026-11-19 (Phase 3 test) — Phase 0b/3 tests it; the notification "Copy" action is the fallback (design §8).

## D14 — iPhone can act as pairing inviter while in the foreground

A foreground app may run an `NWListener`; accepting incoming TCP does not need Local Network permission (TN3179),
and the listener must close when the app goes to the background
([TN2277](https://developer.apple.com/library/archive/technotes/tn2277/_index.html)). Not verified on a device yet.

## D15 — How a desktop without a camera joins — **approved 2026-11-19: reverse QR (option 2)**

Design §5: "any device in the group shows a QR". A Windows PC (or a Mac whose webcam is awkward to point at a
screen) cannot scan. Options:

1. Desktops scan with the webcam (Mac and laptops only).
2. **Reverse QR (proposed):** the new desktop shows a QR, and a member (Android or iPhone) scans it and runs the
   same handshake towards the desktop, which listens anyway. The cryptography is unchanged; only who shows the QR
   changes.
3. Typed short code — needs a PAKE (D4), adds a second protocol.

Implemented in Phase 1 (core: roles of the handshake do not depend on who shows the QR) and Phase 2/3 (UI).

## D16 — Mobile project structure (Phase 0b)

- Expo SDK 58 with Continuous Native Generation: `ios/` and `android/` are generated by `expo prebuild` and not
  committed. Native behaviour lives in our own sources:
  - `mobile/modules/kitedrop-native/`: local Expo module (UI bridge). Its Android part also holds the
    foreground service and boot receiver; their manifest entries merge into the app.
  - `mobile/native/ios/KitedropCore/`: a pure-native CocoaPod = Rust core (static xcframework) + UniFFI Swift
    bindings + shared Swift (app group, upload observer). No React Native, so the share extension links it
    without a JS runtime (design §4).
  - `mobile/targets/share/`: the share extension, added by `@bacons/apple-targets` (maintained Expo-community
    plugin, v5); `pods.rb` links `KitedropCore` into it.
- Android package segment `native` is a Java keyword, so the module package is `com.mucahitimre.kitedrop.bridge`.
- Toolchain: Node ≥ 22.13 (Expo 58), JDK 21 for Gradle, Android SDK 37 / NDK 27.1 (pinned by React Native 0.88);
  `scripts/mobile-env.sh` sets them on macOS. Rust → mobile: `scripts/build-mobile-core.sh` (cargo-ndk, xcframework).
- React Native 0.88 targets SDK 36, so the Android 17 local-network runtime permission (D12) is not yet required;
  it becomes required when the target moves to 37.

## D17 — Spike-only shortcuts (removed in Phase 1/3)

`spike/` (tiny_http server, desktop prober) and the `kitedrop-ffi` functions that use it exist only for Phase 0b.
Keys are plain files (app files dir / app group container) instead of Keystore/Keychain; the iPhone pins the test
server with a spike-only `/spike/register` endpoint instead of real pairing. The HTTP stack for the product is
chosen in Phase 1.

## D18 — Runtime stack of the core (Phase 1)

| Need | Crate | Why |
|---|---|---|
| async runtime | `tokio` 1 | de-facto standard; required by the HTTP crates below |
| HTTP listener | `axum` 0.8 (hyper 1) | maintained by the tokio project; streaming request bodies, small feature set (`http1`, `json`, `tokio`) |
| HTTP client | `reqwest` 0.13, **no TLS, no default features** | plain HTTP on the LAN only (design §6); streaming upload bodies with an explicit `Content-Length` |
| persistence | `rusqlite` 0.43 (bundled SQLite) | one transactional file for queue, outbox, seen-cache and group state; WAL + `synchronous=FULL` so a state written before a network call survives a crash (design §3) |
| mDNS | `mdns-sd` 0.22, optional feature `mdns` | pure Rust, maintained; off for iOS builds (no multicast entitlement — the app uses Bonjour through the Network framework and passes results in with `Node::add_discovered`) |
| interfaces / netmask | `if-addrs` 0.15 | real prefix length per interface for the scan size (design §7) |

The node owns a small tokio runtime (2 workers). Network methods of `Node` are `async` and run on that runtime, so
they can be awaited from any executor (Tauri, UniFFI async) or none.

## D19 — Platform services through one `Host` callback interface

Clipboard writes, saving to Photos, HTTPS POST for Expo push, events and platform-only network checks are calls
from the core into the app (`Host` trait; UniFFI callback interface on mobile). Consequence: the core contains **no
TLS stack** — the only internet call (Expo push, design §9) goes through the platform's HTTP client, which already
handles system trust stores and proxies.

## D20 — A joiner's group chain starts at the parent of the version it was given (anchor)

The accept message carries the new group version and its parent, not the full history. The joiner anchors on the
parent (authenticated by the pairing PSK) and verifies the new version as its child (signed by the inviter it
pinned through the QR, joiner is a member). History before the anchor is never needed: acceptance only looks at
the parent. Anchoring on the parent rather than on the new version matters when the new version loses a fork
(two pairings at once, or a pairing during a rename): the joiner can then switch to the winner like everyone
else (review finding, 2026-11-19).

## D21 — Upload answered `not_member`: push the group once, then retry; `POST /v1/group` needs no request auth

Right after pairing, a member may not have the version that added the sender yet. On `not_member` the sender pushes
its group state to that listener (`POST /v1/group`) and retries the upload once; a second `not_member` fails the
send as protocol.md §11 says. For this to work the push cannot require the listener to know the sender, so
`POST /v1/group` has no request authentication: each version is accepted only if it chains onto the listener's
own version and is signed by a member of its parent, and each record only if its signer is a member — the
content authenticates itself. (The first implementation required membership and the recovery could never work —
review finding, 2026-11-19.)

## D22 — Former members may read `GET /v1/group`

A device removed while offline must learn that it was removed (design §5). `GET /v1/group` therefore accepts a
signed request from any device that appears in a stored version of the chain, not only the current one. A former
member gets the versions only — no device records, so no addresses and no iPhone push token. Every other endpoint requires current membership.
The member who removes a device also pushes the new version to it directly.

## D23 — v1 core listens and publishes IPv4 only

Link-local IPv6 needs scope ids that differ per device and interface; home networks always have IPv4. The QR
format and address strings already allow `[v6]:port`, so adding IPv6 later is not a protocol change.

## D24 — Text and links are limited to 8 MiB

They go to the clipboard; larger content is a file. Senders refuse larger text up front; receivers answer
`record_too_large`.

## D25 — iPhone share extension: `prepare_upload` + `Node::adopt_upload`

The extension has no running node. `prepare_upload` (stateless) seals the envelope into the shared container and
returns the URL and signed `Authorization` for the background session plus a small JSON record; the app adopts that
record into its queue (`sending`) and fetches the receipt with `GET /v1/receipts/{id}` (D8). If the recipient has
no receipt yet, the same envelope is uploaded again; the seen-cache makes that idempotent.

## D26 — Fork losers' changes are re-applied by whoever sees them

Protocol §3.2 says the author of the losing version re-applies it. A change whose effect is already in the winner
produces no new version, so letting any device that observes the lost version re-apply it is equivalent and does
not need to know who authored it. Concurrent re-applications are themselves resolved by the same fork rule.

## D27 — Fork rule: a removed signer never wins

Review finding (2026-11-19): with "smaller hash wins" alone, a device that was just removed (for example a stolen
phone) could sign a competing version that removes the remover, change `updated_at` until its hash is smaller, and
take over. Rule now (protocol.md §3.2): a version signed by a device that the competing version removes never
wins; if each removes the other's signer, the version a device already holds stays; otherwise the smaller hash
wins. Known limit: in that mutual-removal race, devices that received the attacker's version first keep it, so
the group can split. The owner then removes the device again from a device that shows the wrong list, or pairs
the affected device again. Accepted: it needs a stolen, unlocked device racing the owner's removal, and the
remover itself can no longer be pushed out.

## D28 — Rejected receipts for outbox items

An iPhone that cannot accept an outbox item for good (expired, failed decryption, …) answers with a receipt of
status `rejected` and the error code, so the sender shows `failed(rejected:<code>)` at once instead of `waiting`
for 7 days (design §3, no silent failures). Passing failures (network, storage, Photos) are skipped and retried at
the next poll, and one item never blocks the others.

## D29 — Other hardening from the Phase 1 review

- Transfer rows are written conditionally: a final state is never overwritten by a stale copy (cancel or expiry
  during an attempt, presence kicks). Expiry skips sends with an attempt in flight.
- Request bodies idle for 60 s are abandoned; client reads time out after 60 s; JSON answers from peers are
  capped at 256 KiB (scans talk to any host on the LAN).
- A flood of `POST /v1/challenge` evicts the oldest unused challenge instead of locking members out.
- Discovered addresses are capped at 4 per device; coalesced pushes are delayed to the end of the 30 s window
  instead of dropped; leftover spool files are removed at start.
- Known and accepted for now: SQLite calls run on the node's async workers (4 threads). Fine at this scale;
  revisit if the listener stalls under load (Phase 4 measurements).

## D30 — Desktop app choices (Phase 2)

- **UI without a build step:** static HTML/JS in `desktop/ui/` with `withGlobalTauri`; no npm toolchain for the
  desktop. CSP `script-src 'self'`; names and file names from other devices are set with `textContent` only.
- **Plugins (official, 2.x):** single-instance (Send to / second launch forward their arguments), autostart
  (LaunchAgent on macOS; enabled once on first run), global-shortcut (`Cmd/Ctrl+Shift+K` = send clipboard),
  notification, clipboard-manager, dialog (file picker).
- **Identity:** `keyring` 3 (macOS Keychain, Windows Credential Manager), 64 bytes under service
  `com.mucahitimre.kitedrop` (design §5).
- **Expo push (D19):** `reqwest` blocking with `native-tls` (Security.framework / SChannel): system trust store,
  no C crypto build for Windows.
- **Sleep assertion (design §9):** `IOPMAssertionCreateWithName(PreventSystemSleep)` / `SetThreadExecutionState`
  on a dedicated thread while the outbox holds items, released after at most 2 h.
- **Windows installer:** NSIS, per-user since D47 (was `perMachine` with administrator rights for the inbound
  firewall rule), Private-profile firewall rule and a "Send to" shortcut (`kitedrop.exe --send <files>`) for
  the installing user. MSI is not built (WiX runs only on Windows). Built on the Mac with `cargo-xwin`
  (`scripts/build-desktop.sh windows`; owner approved accepting Microsoft's CRT/SDK license, 2026-11-19).
  The installer is unsigned: SmartScreen shows a warning until a code-signing certificate exists.
- **macOS:** `LSUIElement` (no Dock icon), Local Network usage string and `_kitedrop._tcp` in Info.plist.
  Release builds are ad-hoc signed until a Developer ID certificate is set up (stop point 2).
- **Debug-only dev mode:** `KITEDROP_DEV_DIR` and `--pair` (see desktop/README.md) for tests that must not touch
  the installed app; compiled out of release builds.

## D31 — Desktops pair by copying and pasting the pairing link — **approved 2026-11-19**

Two desktops without a phone cannot pair: neither can scan. Owner chose (of: paste link / Mac webcam scan / only
through a phone) the paste link. The pairing window shows "Copy link" under every QR (normal and reverse) and a
field to paste a link from another device; pasting runs exactly the scan path (`Node::pair`). The link carries the
same 256-bit code, valid 60 s and once, so the cryptography is unchanged (protocol §4.3 still holds: no PAKE is
needed for a high-entropy code). Accepted risk: a channel used to move the link (chat, e-mail, a synced
clipboard) sees the code for that minute and could pair first; the user then sees an unexpected device in the
list and removes it.

## D32 — Mobile apps (Phase 3)

- **FFI:** `kitedrop-ffi` exposes the frozen `Node` API as `KitedropNode` (UniFFI object; async methods become
  Kotlin `suspend` / Swift `async`), a `NodeHost` callback interface, and stateless helpers for the share
  extension (`generate_identity`, `prepare_upload`, `qr_matrix`). iOS builds leave out the `mdns` feature.
  Core additions (no changes): `Node::member_keys`, `Node::addresses`.
- **Android:** one node per process, started by the `specialUse` foreground service (boot, update, app open).
  Identity: 64 bytes encrypted with an AES-GCM key held in the Android Keystore. Received files land in the
  app's private folder and the host copies them into `Downloads/kitedrop` through MediaStore (Android 10+).
  Text/links: clipboard write is attempted and the notification always has a "Copy" action (design §8, D13).
  Share target: a native `ShareActivity` dialog (no React Native) that copies shared content into the cache and
  sends it. mDNS runs without a multicast lock; record addresses and the scan are the fallback (not verified
  whether Android delivers mDNS replies without the lock).
- **iPhone:** node runs only while the app is in use or relaunched for the share extension's background
  session (listen off, mDNS off). Identity in the Keychain, access group = the app group, so the extension
  uses the same keys (not verified on device yet). Bonjour through `NWBrowser` feeds `add_discovered`; a
  `PolicyDenied` browser state reports `local_network_denied`. Photos/videos go to Photos when add-only
  access is granted, other files to `Documents/kitedrop` (Files app), text to the pasteboard. The app writes
  the device list to the app group for the extension; the extension writes one upload record per send into
  `pending/`, which the app adopts (D25).
- **UI:** Expo Router screens in `mobile/src/app/` (devices, activity, add device: scan / show code
  (Android) / paste link, pairing deep link `kitedrop://pair`, compose, device). QR codes are drawn from the
  core's module matrix, so no QR library is added. The phone's own camera app can scan a pairing QR too: the
  `kitedrop` URL scheme opens the pairing screen, which still asks for a tap.
- **Push to iPhone (design §9):** needs an Expo project id (EAS) and APNs credentials — external accounts, stop
  point 2. Until the owner sets them up, the iPhone gets items when its app opens or is refreshed.
- The Phase 0b spike crate and scripts are removed (D17); `scripts/mobile.sh` builds and installs the apps.

## D33 — macOS builds must be properly signed (Local Network permission)

Seen 2026-11-19: the Tauri release bundle was only linker-signed (ad-hoc, identifier
`kitedrop_desktop-<hash>`). With the Local Network toggle on, all outgoing LAN connections of the app failed;
re-signed with the owner's Developer ID (identifier `com.mucahitimre.kitedrop`, hardened runtime) they worked
immediately. `scripts/build-desktop.sh mac` takes the identity from `APPLE_SIGNING_IDENTITY` (never stored in
the repo). Notarization (Apple ID / API key) stays for Phase 5 (stop point 2). Follow-up: when outgoing probes
fail with "no route to host" on macOS while other members are known on this subnet, report
`local_network_denied` instead of `ap_isolation_suspected` (Phase 4 heuristics).

## D34 — A device in a group never leaves it silently when pairing

Seen 2026-11-19: the Android phone, a member of the Mac's group, scanned the *normal* QR of a newly installed
Windows PC (the default tab) and, following the protocol, joined the PC's single-member group — leaving the
Mac and the iPhone without any warning. The rule now (protocol.md §4.4): the device that is alone joins the
other's group whichever QR was shown (a lone shower of a normal QR accepts the offer flow); two devices that
both have other members refuse with `already_in_group`. No message format changes. Regression tests:
`group_member_scanning_lone_device_adds_it`, `devices_in_two_groups_do_not_merge_silently`.

Also seen in the same test: every send from Windows failed because the envelope was synced through a
read-only handle (`FlushFileBuffers` needs write access on Windows); fixed in the sender. CI does not run on
Windows yet — Phase 5 adds a Windows job so this class of bug is caught before a device test.

## D35 — Desktop notifications with actions; UI refresh (Phase 3, owner request)

- Received file → "Open" / "Copy" / "Show in folder" ("Copy" puts the file itself on the clipboard: macOS
  `osascript` with a POSIX file, Windows PowerShell `Set-Clipboard -LiteralPath`); link → "Open link" / "Copy"; text → "Copy" (the item is already on
  the clipboard; the button copies it again). Clicking the notification shows a received file in its folder
  (selected; owner request 2026-11-20, it used to open the file), opens a link, copies a text; problem
  notifications open the main window. macOS: `UNUserNotificationCenter` categories and a delegate (needs the app
  bundle; bare debug binaries fall back to the notification plugin). Windows: toast buttons through
  `tauri-winrt-notification` (the crate the plugin itself uses), AUMID = bundle identifier. Targets live in a
  small in-memory table (last 50), so buttons of very old notifications do nothing.
- Main window: device cards with platform icons and online state, inline rename, two-click remove, files can be
  dropped on the main window, received files open on click with "Show in folder", relative times.

- Mobile UI refresh: same palette as the desktop; icons from `expo-symbols` (Expo's own module: SF Symbols on
  iOS, Material Symbols on Android, so both look native; no third-party icon font). Installed with
  `npm install --force` because `npx expo install` stops on an existing peer conflict (react-dom 19.3.1 wants
  react 19.3.1; Expo SDK 58 pins 19.3.0); `--legacy-peer-deps` was tried and rejected because it dropped
  Babel/Metro packages from the lockfile.
- The isolation warning waits for two silent presence rounds; a freshly started app showed it for seconds.

## D36 — Open-source packaging (Phase 5)

- **CI** (`.github/workflows/ci.yml`): Linux (core, cli, ffi: fmt, clippy, tests incl. RFC 9180 vectors),
  Windows (whole workspace incl. the desktop crate) and a mobile typecheck. macOS is not in CI: the full
  `scripts/ci.sh` runs on a Mac before every commit (project rule), and macOS runner minutes cost ten times
  Linux minutes on a private repository.
- **Release** (`.github/workflows/release.yml`) on `v*` tags: Windows NSIS (unsigned, design §10), macOS universal
  `.dmg`/`.zip` signed and notarized by Tauri when the secrets exist, Android arm64 APK re-signed with
  `apksigner` when a release keystore secret exists; a **draft** release with SHA-256 sums, published by the
  owner. Every secret is optional so forks and early tags still build; missing ones are reported as warnings.
  Notarization uses an App Store Connect API key (Tauri's documented `APPLE_API_*` variables) rather than an
  Apple ID password, so it can be revoked separately.
- **Supply chain:** third-party actions are pinned to full commit SHAs (version in a comment); the Tauri CLI
  (`@tauri-apps/cli@2.12.6`) and `cargo-ndk 4.1.2` are pinned to the versions used locally.
- **TestFlight** (`scripts/testflight.sh`): `xcodebuild archive` + `-exportArchive` with `method
  app-store-connect`, `destination export|upload`, `testFlightInternalTestingOnly` (keys checked in
  `xcodebuild -help`). It uses the account signed in to Xcode, so no App Store Connect key is stored anywhere.
  Not run yet: it needs the App Store Connect app record (owner, stop point 2). Export compliance
  (`ITSAppUsesNonExemptEncryption`) is left to the owner.
- **Mobile icons** are drawn from the desktop mark by `scripts/make-mobile-icons.swift` (CoreGraphics, no extra
  tools): opaque full-bleed iOS icon, Android adaptive layers with the mark inside the safe zone.
- **License holder** in `LICENSE`: the owner's name, as in the owner's other repositories.
- **README** follows the layout of the owner's Shutterbar README (owner request): logo, tagline, badges, hero
  image, essentials, why / solution, usage, troubleshooting, architecture, limitations, roadmap. Images in
  `docs/images/` were taken with test devices (`kitedrop daemon`, a development desktop run, the iOS
  simulator) so no real device names appear.
- **First CI run (2026-11-19) found three real problems**, all fixed: (1) on Windows, Git checked the test
  vectors out with CRLF and the byte comparison failed → `.gitattributes` keeps `protocol/vectors/*.json` LF;
  (2) on Linux an item parked before the sender had the iPhone's push token never got a push → a record that
  brings a new or changed token now triggers a push when items wait (test `push_follows_a_token_that_arrives_later`,
  checked to fail without the fix); (3) `npm ci` failed on the react-dom 19.3.1 peer conflict → `react-dom`
  pinned to 19.3.0, the version Expo SDK 58 lists (`expo/bundledNativeModules.json`). That also unblocked
  `expo lint` (eslint-config-expo), which now runs in CI; its three findings (setState inside effects) are fixed.

## D37 — Progress of large sends (owner request, 2026-11-19)

- The owner asked for a progress bar for large files. The core counts bytes in both phases of a send: reading the
  source while sealing and handing envelope chunks to the HTTP connection while uploading. It reports them as
  `Event::TransferProgress` (files ≥ 1 MiB, at most every 200 ms, always at 100 %) and keeps the latest value in
  memory for `Node::progress`; nothing is persisted or sent on the wire. Upload bytes count when they are handed to
  the connection, so the bar can run slightly ahead of what the receiver has stored; *Delivered* still waits for the
  receipt.
- Desktop: a progress event updates only that row (bar, percent, "x of y", speed, time left); the full re-render
  stays on state changes. Mobile: progress is part of `transfers()`; rows show the same bar. Receiving devices show
  no progress yet.

## D38 — Folders are sent as a .zip (owner report, 2026-11-20)

- Dropping a folder on the desktop app did nothing (only files were accepted, silently). Folders are now offered
  in the send window and zipped when a target is chosen, as AirDrop does: entries under the folder's own name,
  symbolic links stored as links (app bundles need them) and never followed, modification times kept,
  `.DS_Store` skipped. Archives go to the app's cache (`outgoing/`) and are removed after a day; the core seals its
  own copy at once. Nothing sendable now produces a notification.
- Crate: `zip` 9.8 (zip-rs, maintained), write side only, `deflate-flate2-zlib-rs` (pure Rust) and `chrono` for
  local modification times. The archive was checked with three independent readers (`unzip -t`, Python
  `zipfile`, `ditto`).
- Compression level: default deflate. Measured on a 1.9 GB app bundle (ChatGPT.app, release build, external SSD):
  default 19.2 s → 836 MB, level 1 10.7 s → 1036 MB; at the 25 MB/s seen on Wi-Fi both total about 52 s, and the
  default leaves a smaller file on the receiver.
- The send window shows zipping progress (bytes of content read, ~5 updates a second), marks the chosen device and
  disables the others until the send is queued (owner feedback: "Zipping the folder…" looked idle and the devices
  still looked clickable).

## D39 — macOS share extension — **approved 2026-11-20 (option a)**

- "Share → kitedrop" in Finder, Safari and other apps. Design v2.6 moves this from "out of v1" into v1.
- The extension (`desktop/macos-share`, Swift/AppKit, `com.apple.share-services`, sandboxed as every app extension
  must be; keys checked against Xcode's own Share Extension template) sends nothing itself: it hands file paths, a
  web link or text to the app as `kitedrop://send?file=…|link=…|text=…` and closes. The app (URL scheme in its
  Info.plist, `RunEvent::Opened`) opens its usual send window, the same flow as Windows "Send to". This keeps all
  sending, keys and network access in one place and needs no app group: the app is not sandboxed and reads the
  paths directly.
- Activation rule `TRUEPREDICATE` (as Xcode's template): kitedrop appears for everything; not accepted by the App
  Store, fine for Developer ID distribution.
- Build: `scripts/build-mac-share.sh` compiles with `swiftc` (`-application-extension`, entry `_NSExtensionMain`,
  universal in CI), signs the extension with its sandbox entitlement; `tauri.conf.json` copies it into
  `Contents/PlugIns`, and Tauri signs the app around it without `--deep`, so the extension's signature stays
  (checked with `codesign --verify --deep --strict`). CI imports the Developer ID certificate into a temporary
  keychain before both are signed.
- Any app or web page can open a `kitedrop://send` URL. It only fills the send window; nothing is sent until the
  user picks a device, and only to the user's own devices (SECURITY.md).
- Not verified yet: whether macOS lists the extension without enabling it in System Settings → Extensions →
  Sharing, and that a sandboxed share extension may open the URL (needs the installed app).

## D40 — iPhone share extension: app look, every shared item (owner feedback, 2026-11-20)

- The extension's picker was plain filled buttons ("looks very old"). It now uses the app's palette (light and
  dark), the app mark, a summary of what is shared ("3 photos", file name, "Link") and device cards with platform
  icon, online dot and status; the chosen card is marked with a spinner, the others are dimmed, and the result is
  shown with a check or warning before the sheet closes.
- It used to send only the first attachment (`.first`) when several items were shared. Now every item gets its own
  envelope and background upload, one after the other.
- The card no longer says an offline target receives the item "when it is back": whether the background upload is
  retried after it fails is not verified.

## D41 — Dependency alerts at the public launch (2026-11-20)

- Dependabot reported 19 alerts on the first push of the public repository. All npm ones came from build and lint
  tooling, none from code in the apps: `@bacons/apple-targets` (Xcode project editing at prebuild) pulled
  `@expo/plist` 0.0.18 → `@xmldom/xmldom` 0.7, `uuid` 8 and `glob` 10/13; eslint plugins pulled `minimatch` 9/10.
- Fixed with npm `overrides` in `mobile/package.json`: `@bacons/xcode` uses `@expo/plist` ^0.5.4 (xmldom 0.8.15)
  and `uuid` ^11.1.1; `glob` ^14.0.2; `minimatch` 7–11.0.0 → ^11.0.1. Checked: `npm ci`, `npm audit` 0
  vulnerabilities, typecheck, lint, prebuild of both platforms (the share extension target is still added), and
  release builds installed on both phones.
- Rust `glib` (GTK, unsound iterator): only in the Linux dependency tree of Tauri (`cargo tree -i glib` is empty
  for macOS, Windows, Android and iOS); no Linux build is shipped. Dismissed as "vulnerable code not used".

## D42 — Copy on macOS, live online state and share sheet suggestions on iPhone (owner feedback, 2026-11-28)

- **macOS "Copy" on a received file did nothing.** It ran `osascript -e 'set the clipboard to (POSIX file …)'`.
  Measured on macOS 27: the command exits 0 and leaves the pasteboard with **zero items** (the inspector was
  checked first on `pbcopy` text, which showed one item). Replaced by a native `NSPasteboard` write
  (`objc2-app-kit`, same objc2 family the notifications already use): one pasteboard item with
  `public.file-url` (Finder pastes the file) and, for images, `public.png` (PNG files, original bytes) and
  `public.tiff` (any image, through `NSImage`), so chat, mail, Notes and browsers paste the picture. Checked:
  the written URL, PNG bytes equal to the file, `NSImage(pasteboard:)` reads it. Windows path unchanged.
- **iPhone share sheet showed the Mac offline while sending worked.** The extension showed `online` from
  `devices.json`, which the app writes on its own runs (often while the Mac looked offline to a suspended app);
  sending goes to the last known address and does not depend on it. The extension now asks every known address
  `POST /v1/challenge` (no auth, protocol.md §6; 2 s timeout, all addresses at once) and shows the result; the
  address that answered is also the one the upload uses.
- **Last used device first, and in the share sheet's top row** (owner request: "like the last WhatsApp chat").
  After each handed-off send (extension and app) the device id is stored in the app group and an outgoing
  `INSendMessageIntent` is donated with `conversationIdentifier` = device id, the device name as
  `speakableGroupName` and a 360 px platform image; the extension declares `IntentsSupported:
  INSendMessageIntent`. Tapping the suggestion opens the extension with `extensionContext.intent`; it waits for
  the live check of that device and sends straight away. Source: Apple, "Supporting suggestions in your app's
  share extension" (read 2026-11-28). The ranking of the top row is iOS's own; that a kitedrop device appears
  there after a few sends is **not verified** until tried on the phone. Donations of a removed device are not
  deleted yet; tapping such a suggestion shows the normal list.
- macOS file notifications keep only the "Copy" action (owner choice, 2026-11-29). With more than one action
  macOS shows them behind an "Options" menu; one action is a button on the notification. Clicking the
  notification still shows the file in Finder; "Open" is gone on macOS (open it from Finder). Windows toasts
  keep all three buttons, they are shown directly. The "Options" grouping is observed behaviour, not stated in
  Apple's documentation (it only says banners show at most two actions).
- Apple's article says to replace `NSExtensionActivationRule = TRUEPREDICATE` before App Store review; this
  matters for TestFlight / App Store, not for the current development installs.
- Device cards in the iPhone share extension (and the suggestion image) show the platform's mark in its colors
  instead of a generic device symbol (owner request, 2026-11-29): Apple logo (SF Symbol `apple.logo`) on
  graphite, four white panes on Windows blue, the Android robot head in Android green on its navy. Drawn in
  code (`KitedropShared.platformTile`), no image assets. The Android robot is CC BY 3.0 (attribution in the
  README); the marks are used only to name the kind of device. Whether Apple's SF Symbols terms allow
  `apple.logo` here is **not verified** beyond it being a symbol Apple ships for referring to Apple.

## D43 — Desktop: one notification per batch, Copy all, a folder per day (owner feedback, 2026-11-29)

- "15 files sent, 15 notifications, Copy on each" did not work for the owner, and the single "Copy" button
  (D42) removed the way to the folder he needs. Now files from one sender that arrive less than 120 s apart
  form a batch with one notification, posted 1.5 s after the last file and updated in place (same request
  identifier; macOS replaces a delivered notification with the same identifier). Title "15 files from …",
  body "first name and 14 more — saved to Downloads/kitedrop/2026-11-29".
- macOS: one action, "Copy" (one file) or "Copy all" (a batch), so it stays a button; clicking the notification
  opens Finder with every file of the batch selected (`NSWorkspace.activateFileViewerSelectingURLs`). Copy all
  writes one pasteboard item per file with its file URL and, for PNG files, the PNG bytes; TIFF only for a
  single image (a phone screenshot as TIFF is ~15 MB). Checked on the real pasteboard: three files, each with
  `public.file-url` and `public.png`. Seen while testing: a process that exits right after writing loses the
  later items' file URLs; the running app is not affected, the test waits one second.
- Windows: toast buttons are shown directly, so "Open" / "Copy" / "Show in folder" for one file and
  "Copy all" / "Show in folder" for a batch; Windows toasts are not replaced in place, so a long batch can show
  more than one toast (debounced the same way). Checked with a cross-compiled clippy run, not on a Windows PC.
- Received files are moved into `Downloads/kitedrop/<YYYY-MM-DD>/` (local date) by the desktop host after the
  core stored them (`Host::deliver_file` may move the file); free names come from the core's `reserve_name`,
  now public. Phones are unchanged (iPhone: Photos / Files, Android: `Downloads/kitedrop`).

## D44 — Platform marks everywhere; Android share suggestions (owner request, 2026-11-29)

- Owner: "evet ikisini de yap, Android'e de uygula" — (1) Android gets what the iPhone got in D42 (last used device
  first, suggestion in the system share sheet, platform marks on the cards); (2) the apps' own device lists
  (phone app, Mac/Windows window) show the same marks.
- One drawing in a 100×100 space, kept in three places: `desktop/ui/app.js` (inline SVG, constant markup),
  `mobile/src/lib/platform-mark.ts` (SVG through `react-native-svg`, added with `npx expo install`, SDK 58
  version 15.16.0, `npm audit` 0) and Android `PlatformMark.kt` (Canvas). Mac: white Apple logo on graphite;
  iPhone: dark Apple logo on light grey (it was not shown before; the two Apple devices stay apart); Windows: four
  white panes on blue; Android: green robot head on navy. The iPhone share extension keeps D42's SF Symbol.
- Apple logo outside the share extension: Simple Icons path (CC0), not the SF Symbol, because Apple's SF Symbols
  licence limits them to Apple platforms. Simple Icons has no Windows logo (removed at Microsoft's request), so
  the panes are our own geometry. Trademarks only label the kind of device (README).
- Android Sharing Shortcuts (developer.android.com, "Provide Direct Share targets", read 2026-11-29): a
  `share-target` for `ShareActivity` with category `com.mucahitimre.kitedrop.category.DEVICE` in the module's
  `res/xml/kitedrop_shortcuts.xml`; the launcher activity references it through `android.app.shortcuts`
  meta-data, added by the config plugin `mobile/plugins/with-share-shortcuts.js` (the `android/` folder is
  generated). After each send (share screen and app) `ShortcutManagerCompat.pushDynamicShortcut` publishes one
  long-lived shortcut per device (`device-<id>`, name, adaptive platform mark: full-bleed tile with the mark in the
  middle 72/108); shortcuts of removed devices are removed. Picking one opens `ShareActivity` with
  `EXTRA_SHORTCUT_ID`; it reports the use and sends without the dialog. `androidx.core` 1.13.1 is declared for
  `ShortcutManagerCompat` and `PathParser` (the app resolves the highest version). The share-sheet ranking is the
  system's; that kitedrop appears in its top row is **not verified** on the phone yet. From the launcher's
  long-press menu the shortcut opens the app.
- Android share screen: the plain text list became device cards (mark, online dot, name, status) built in code;
  the last used device is first. Checked: prebuild puts the meta-data on `MainActivity`, the release APK builds.


## D45 — App declares `INSendMessageIntent` for share sheet suggestions (2026-11-29)

- The iPhone app's `Info.plist` now lists `INSendMessageIntent` in `NSUserActivityTypes` (set in
  `mobile/app.json`; prebuild keeps Expo Router's own entry next to it). Apple's guide "Supporting suggestions in
  your app's share extension" names only the extension's `IntentsSupported`, but developers report that
  donations fail with `IntentsErrorDomain` 1901 when the app does not declare the intent type. Declaring it is
  harmless; whether it was the reason the top-row suggestion did not show yet is **not verified**.

## D46 — A file batch ends when its notification is acted on; clicking keeps the focus elsewhere (2026-11-29)

Owner report after D43: a single photo was clicked, a second photo sent later showed "2 files", and clicking
the notification brought kitedrop's window to the front, so the keyboard was not in Finder.

- A batch now ends as soon as its notification is clicked, copied from or closed; the next file starts a new
  notification. Without any action, files from one sender stay one batch while they arrive less than
  **5 minutes** apart (was 2 minutes; the owner asked for 5). Files that arrived after the notification was
  last updated, but before the action, move to a new notification instead of being lost.
- Closing counts as an action: macOS categories set `CustomDismissAction`
  (`UNNotificationDismissActionIdentifier`), Windows uses the toast's dismissed event with reason
  `UserCanceled` only (a toast that times out into the Action Center was not seen).
- macOS activates the app when its notification is clicked. kitedrop now hides itself
  (`NSApplication.hide`, 150 ms after the click, on the main thread) and then runs the action, so Finder (or
  the browser, or the app in front for copied text) keeps the focus. Notifications that open kitedrop's own
  window are not hidden. Windows does not bring the app forward on a toast click.
- Test: `notify::batch_tests::acting_on_a_notification_ends_its_batch`. That the focus stays in Finder is
  **not verified** until the owner tries it.

## D47 — Windows installs per user; the firewall rule is bound to ports (owner request, 2026-11-30)

Owner report: the 0.1.3 setup asked for administrator rights on a work PC where the owner is not an
administrator, so 0.1.1 (installed per-machine earlier) could not be updated. Owner asked for an install
without administrator rights that updates the running app.

- NSIS `installMode` is `currentUser`: installs to `%LOCALAPPDATA%\kitedrop`, registry under HKCU, no UAC.
  Later setups update that copy without a UAC prompt: the hook stops the running app (below) and the setup
  starts the new one.
- The firewall rule is the one thing that needs an administrator, and the PC's default blocks inbound
  connections (the sender connects to the receiver, so without the rule the PC can send but not receive). The
  rule is now **`kitedrop LAN`: TCP 52525–52534 and UDP 5353 inbound, Private profile**, bound to the ports
  instead of the program path, so a changed install folder keeps it. The post-install hook reads it without
  rights (`netsh … show rule`, exit code 1 = missing) and only when it is missing asks for administrator
  rights once (`runas` on one `cmd /c netsh …`), which also deletes the old program-bound rule `kitedrop`.
  Declining the prompt still completes the install. Silent installs (`/S`) do not ask.
  Trade-off: a port rule also allows another program that listens on those ports; on the Private profile only.
- Uninstall leaves the firewall rule (removing it needs an administrator):
  `netsh advfirewall firewall delete rule name="kitedrop LAN"` from an administrator prompt.
- Moving from a per-machine install (≤ 0.1.3): the per-user setup does not see the HKLM install, so it does
  not try to uninstall it (which would ask for rights). Before copying, the hook stops every kitedrop of this
  user (`taskkill /F /IM kitedrop.exe`): a copy from another folder holds the single-instance lock, and the new
  copy would hand over to it and exit. The first version of the hook (tag v0.1.4, withdrawn before publishing) matched by
  path through Get-Process, which finds nothing from the 32-bit installer (a 32-bit process cannot read a
  64-bit process's path): on the owner's PC 0.1.1 kept running and the new copy exited. Tested with a 32-bit NSIS
  program and two 64-bit dummy processes. At every start the app rewrites a start-at-login entry that is still on to its own path, so
  the old copy does not start at sign-in. The old copy stays in Program Files (with its Start menu entry)
  until an administrator removes it.
- **Not verified on a real move yet:** the installer builds locally; the install on the owner's work PC is
  pending.
- Follow-up: the app does not yet warn when the firewall rule is missing (e.g. the prompt was declined).
- Considered and declined by the owner (2026-11-30): letting a PC without the rule receive by pulling from
  the other devices' outboxes (outbound only). Receiving on Windows needs the rule, so an administrator once.

## D48 — Windows tray icon follows the taskbar theme; test binaries get the app manifest (2026-11-30)

Owner: the icon work that shows on the Mac and the iPhone did not reach Windows. Two causes:

- The platform marks on device cards (D44) came in 0.1.2; the owner's Windows PC still runs 0.1.1 (it could not
  be updated without administrator rights, D47). 0.1.5 brings them; no code change needed.
- The tray icon is a black kite meant as a macOS template image, which the menu bar recolors. Windows shows
  the pixels as they are, so the kite almost disappears on the default dark taskbar (the owner's PC:
  `SystemUsesLightTheme` = 0). On Windows the tray now uses a white kite on a dark taskbar and the black one
  on a light taskbar, read from `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`
  `SystemUsesLightTheme`, and switches when that value changes (`RegNotifyChangeKeyValue` on its own thread).
  The white kite is the black one with its colors inverted (alpha unchanged), so there is one drawing.
  Tests: `tray_icon_tests` (white kite keeps the shape; the registry read matches `reg query` on the PC).
  Not yet seen on the taskbar itself.
- CI on Windows had been failing since 0.1.3: the desktop unit-test binary exited with
  `STATUS_ENTRYPOINT_NOT_FOUND` before any test ran, because tauri-build embeds the Common Controls v6
  manifest only into the app. `build.rs` now embeds the same manifest (`windows/app.manifest`, copied from
  the one in the built app) into every binary of the crate with `/MANIFEST:EMBED /MANIFESTINPUT`, and turns
  tauri-build's own off. Checked: the tests run, the app still carries exactly one manifest. Not checked: the
  Mac cross-build with `cargo-xwin` (lld-link) — the release workflow builds Windows on a Windows runner.
