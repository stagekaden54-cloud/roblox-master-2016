# Android API Compatibility Map

**Scope:** Android NativeShell on `main`, compared with the controller source in `stagekaden54-cloud/roblox-webserver` on `main`.

**Audit type:** static source comparison. This is not a live deployment test and does not prove that the fork's legacy domains are owned by StudWorks or that the source is deployed.

## Host construction

Android loads `Android/NativeShell/res/raw/roblox_settings`.

- `BaseUrl`: `www.freblx.com/`; `BaseMobileUrl`: `m.freblx.com/`.
- `baseUrlSecureWWW()` builds HTTPS on the WWW host.
- `baseUrl()` / `baseUrlWWW()` build HTTP URLs. Several legacy web destinations therefore use cleartext HTTP.
- `baseUrlAPI()` replaces `www.` with `https://api.`.
- `appSettingsUrl()` builds a separate `clientsettings.api.<base-domain>` host.
- `ephemeralCounterUrl()` builds `http://ephemeralcounters.api.<base-domain>`.

**Do not replace these hosts with a guessed StudWorks domain.** First verify domain ownership, DNS, TLS, routing, and the deployed API environment. The client repo's webserver is a fork; controller source alone is not evidence of deployment or domain control.

## Compatibility matrix

Status: **Implemented in source** means a matching controller route exists, not that production behavior has passed integration tests. **Partial** means the route exists but the implementation or client contract has known gaps. **Not found** means no matching route was found in the inspected API controller set.

| Client operation | Client URL path / HTTP | Client contract | Webserver source / status |
|---|---|---|---|
| API login | `/login/v1`, POST form `username`, `password` | On 200 parses JSON and proceeds to authenticated state; handles 400/403 incl. `Captcha`, `Credentials`, `Privileged`, `TwoStepVerification` | `LoginController.LoginV1`; **Implemented in source; contract testing required.** Check response JSON, auth cookie domain/flags, captcha and 2-step behavior. |
| Legacy login | `/mobileapi/login/`, POST form | Parses legacy JSON `Status` field | No matching action; `MobileApiController` only has app-version check. **Not found.** |
| API logout | `/sign-out/v1`, POST | Expects session cleared | `SignOutController.SignOutV1`; **Implemented in source.** Verify configured cookie domain equals StudWorks auth domain. |
| Legacy logout | `/mobileapi/logout`, POST | Legacy mobile logout | No matching action. **Not found.** |
| Legacy user info | `/mobileapi/userinfo`, GET | Client parses legacy user-info JSON | No matching action. **Not found.** |
| Account info | `/users/account-info`, GET | Authenticated; client reads account details | `UsersController.GetAccountInfo`; **Partial.** Server returns `username`, `hasPasswordSet`, `email`; compare exact fields with client parser and age-bracket requirements. |
| Balance | `/my/balance`, GET | Authenticated; client reads `robux` and `tickets` | `MyController.GetBalance`; **Partial.** Legacy currency response. Do not rename to Studs until client, economy, ledger, and transaction flows migrate together. |
| API signup | `/signup/v1`, POST form/JSON | Client legacy form fields include username, password, gender, date of birth, email | `SignupController.SignupV1`; **Partial.** Server accepts several form aliases; verify date/gender normalization and exact response contract. |
| Legacy signup | `/mobileapi/securesignup`, POST | Legacy signup form | No matching action. **Not found.** |
| Username validation | `/signup/is-username-valid?username=...`, GET | Reads validity/error response | `SignupController.IsUsernameValid`; **Implemented in source.** Confirm field casing and shared username policy. |
| Password validation | `/signup/is-password-valid?... `, GET | Username/password in query string | `SignupController.IsPasswordValid`; **Implemented in source, security concern.** Passwords in URLs can be logged; replace with POST body before production. |
| Legacy username/password checks | `/UserCheck/checkifinvalidusernameforsignup`, `/UserCheck/validatepasswordforsignup`, GET/POST | Legacy web validation | No matching routes found. **Not found.** |
| Username recommendation | `/UserCheck/getrecommendedusername`, GET | Query `usernameToTry` | No matching route found. **Not found.** |
| Device initialization | `/device/initialize`, POST form `mobileDeviceId` | Client reads `browserTrackerId` | `DeviceController.Initialize`; **Partial / stub.** Current source returns fixed `browserTrackerId = 0` and placeholder device ID. Not suitable for real tracker/session identity. |
| Android app settings | Separate `clientsettings.api` host: `/Setting/QuietGet/AndroidAppSettings?apiKey=...`, GET | JSON key/value FFlags; client reads numerous flags and analytics config | `ClientSettingsController.QuietGet` plus keyed AndroidAppSettings JSON; **Implemented in source.** Review inherited settings, analytics IDs, and third-party service values before serving to StudWorks clients. |
| App version check | `/mobileapi/check-app-version`, GET | Client expects upgrade action data | `MobileApiController.CheckAppVersion`; **Partial / stub.** Current response always says `UpgradeAction: None`. |
| Ephemeral counters | Separate `ephemeralcounters.api` host: `/v1.1/Counters/Increment`, GET/POST query `apiKey`, `counterName`, `amount` | Client sends session success/crash counters | `CountersController.Increment`; **Partial / stub.** Returns 204 without persistence. |
| Google/Amazon receipt verification | `/mobileapi/google-purchase`, `/mobileapi/amazon-purchase`, POST with receipt metadata in query | Client expects plain-text `OK` / error-like result | No matching actions found. **Not found.** Keep purchases disabled until server-side provider receipt verification, replay protection, and idempotent grants exist. |
| Pre-purchase validation | `/mobileapi/validate-mobile-purchase`, POST form `productId` | Client expects plain text `OK`, `Error`, `Retry`, or `Limit` | No matching action found. **Not found.** |
| Captcha validation | `/captcha/validate/login`, `/captcha/validate/signup` | API host; complete client request flow still needs call-site tracing | No matching controller route found. **Not found / incomplete.** Login can report captcha-required, but the end-to-end challenge flow is not established. |
| Social auth | `/social/postlogin`, `/social/signup`, `/social/update-info`, `/social/disconnect`, `/social/get-uidsignature-timestamp` | Gigya/provider signature and form data | No matching social controller/routes found. **Not found.** |
| Account changes | `/account/changepassword`, `/account/changeemail`, `/my/account/json` | Legacy account forms/JSON | No matching routes found. **Not found.** |
| Account notifications | `/notifications/account` | Client-side use needs further call-site tracing | No matching route found in inspected controllers. **Not found / trace required.** |
| Events | `/sponsoredpage/list-json`, GET | Client expects JSON array | No matching route found. **Not found.** |
| Analytics | `ecsv2.<legacy-host>/pe.png` | GET pixel with event metadata | No matching route found. **External legacy dependency.** Replace with privacy-reviewed StudWorks telemetry or disable. |
| WebView pages | home, games, catalog, profile, inventory, friends, groups, messages, settings, forum, blog, help, upgrades | WebView navigation through legacy HTTP/HTTPS URLs | Not established by API controller inventory. **Legacy web dependency.** Requires separate website route audit. |

## Routes confirmed in inspected backend source

- `POST /login/v1`
- `POST /sign-out/v1`
- `POST /signup/v1`
- `GET /signup/is-username-valid`
- `GET /signup/is-password-valid`
- `GET /users/account-info`
- `GET /my/balance`
- `POST /device/initialize`
- `GET /Setting/QuietGet/{group}`
- `GET /mobileapi/check-app-version`
- `GET|POST /v1.1/Counters/Increment`

The above is a source inventory, not a guarantee that the endpoints are deployed, configured, secure, or compatible at runtime.

## Migration blockers and recommended order

1. **Auth first:** integration-test login/logout, cookie domain/path/Secure/HttpOnly/SameSite, response fields, captcha, and 2-step verification.
2. **Device identity:** replace the placeholder tracker response with a defined, privacy-reviewed session/device initialization contract.
3. **Account/signup:** align exact JSON/form fields, age bracket, email, account state, moderation, and validation semantics.
4. **Economy:** define Studs in backend and client together. Implement authoritative balance/ledger, catalog, provider receipt verification, idempotency, refunds, and audit trail before enabling purchases.
5. **Missing features:** implement StudWorks versions or deliberately disable legacy social auth, captcha, events, account settings, notifications, and web pages.
6. **Transport security:** use HTTPS for every API and WebView destination. Never send passwords in query strings.
7. **Configuration provenance:** audit FFlags and third-party analytics/provider settings before exposing them to StudWorks clients.
8. **Staged cutover:** keep existing hosts unchanged while building contract tests; introduce a staging host, migrate one feature group at a time, then validate on-device.

## Source files inspected

**Android:** `RobloxSettings.java`, `roblox_settings`, `SessionManager.java`, `ActivitySplash.java`, `StoreManager.java`, `SocialManager.java`, `AndroidAppSettings.java`, `RobloxWebFragment.java`.

**Webserver:** `LoginController.cs`, `SignOutController.cs`, `SignupController.cs`, `UsersController.cs`, `MyController.cs`, `ClientSettingsController.cs`, `DeviceController.cs`, `MobileApiController.cs`, `CountersController.cs`, and the keyed Android FFlag JSON file.
