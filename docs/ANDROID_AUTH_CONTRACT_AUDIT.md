# Android Authentication Contract Audit

**Status:** Source inspection complete; no authentication code changed.
**Client:** `stagekaden54-cloud/roblox-master-2016`, branch `main`
**Backend reference:** `stagekaden54-cloud/roblox-webserver`, branch `main`
**Scope:** Android native login, account/session checks, logout, and the corresponding API controller contracts.

> This is a static source audit. It does not prove that either repository is deployed, that the configured hosts resolve to this backend, or that live authentication works.

## Executive summary

The Android client posts URL-encoded credentials to `POST /login/v1`. The backend accepts form fields, so the basic request encoding is compatible. The success response includes `userId`, which the client reads.

However, several response and security-contract mismatches must be resolved before this flow is safe for production. No API hostname, endpoint, or credential behavior was changed during this audit.

## Findings

### A-01 — Account-info response does not match Android parser

**Severity: High — account age and email state can be wrong**

Client:
- `Android/NativeShell/src/com/roblox/client/managers/SessionManager.java`
- `onAccountInfoReceived()` reads `AgeBracket` and `Email.Value`.
- Missing `AgeBracket` defaults to `1`, which the client interprets as under 13.
- Missing `Email` object means the email is not populated.

Backend:
- `Api/Controllers/UsersController.cs`
- `GET /users/account-info` returns `username`, `hasPasswordSet`, and `email` (a string).
- It does not return `AgeBracket` or the nested `Email.Value` object.

**Required resolution:** Agree on one canonical response DTO. Do not infer or fabricate age data. Return a verified age-bracket value only if the backend has a trustworthy source; otherwise update the client to represent “unknown” distinctly from “under 13.” Define email shape and verification state explicitly. Add contract tests for both parties.

### A-02 — Login failure envelope does not match client parser

**Severity: Medium — error handling falls back to generic messages**

Client:
- `SessionManager.callLoginWithApi()` handles HTTP 403 by reading `responseJson.getString("message")`.
- It expects values such as `Captcha`, `Credentials`, `Privileged`, and `TwoStepVerification`.

Backend:
- `Api/Controllers/LoginController.cs` returns errors in the form `{ errors: [{ code, message }] }`.
- The 403 incorrect-credentials response uses a nested `errors[0].message`; it does not provide the top-level `message` expected by Android.
- The backend's current login path does not implement the client's full captcha or two-step-verification result contract.

**Required resolution:** Define a stable, documented error schema and update client parsing to handle it defensively. Do not claim captcha or two-step verification support until challenge issuance, verification, and successful continuation are implemented and tested.

### A-03 — Authentication cookie is configured insecurely at login

**Severity: Critical — production blocker**

Backend:
- `Api/Controllers/LoginController.cs`, both login actions.
- Cookie options currently set `HttpOnly = false` and `Secure = false`.
- This permits script access to the session cookie and does not require HTTPS transport at the cookie layer.

**Required resolution:** Set `HttpOnly = true` and `Secure = true` for production HTTPS. Use a deliberate SameSite policy compatible with the actual client/WebView architecture. Keep development exceptions isolated to an explicit local-development configuration; never silently weaken production settings. Review cookie domain and path configuration against the actual deployed host.

### A-04 — Login/logout cookie attributes are inconsistent

**Severity: High — session invalidation may be unreliable**

Backend:
- Login sets `HttpOnly=false`, `Secure=false`, `SameSite=Lax`, a one-year expiration in `/login/v1`, and a 14-day expiration in `/v2/login`.
- Logout sets `HttpOnly=true`, `Secure=Request.IsHttps`, `SameSite=Unspecified`, expires at Unix epoch, and uses the configured cookie domain as-is.
- Login normalizes a configured domain by adding a leading dot when absent; logout does not use the same normalization.

**Required resolution:** Centralize cookie creation/deletion so name, normalized domain, path, Secure, HttpOnly, and SameSite policy are consistent. Expire the exact same cookie scope that was issued. Decide on one session lifetime and enforce it server-side as well as in the cookie.

### A-05 — Android HTTP helper can log credential-bearing POST bodies

**Severity: Critical — credential exposure through device logs**

Client:
- `Android/NativeShell/src/com/roblox/client/http/HttpAgent.java`
- In the IOException path, `readUrlToBytes()` logs the URL and, when a POST body exists, logs the entire POST body.
- `SessionManager.callLoginWithApi()` sends username and password in that form body.

**Required resolution:** Remove POST-body logging entirely. Do not log passwords, tokens, cookies, authorization headers, or raw authentication responses. Keep only sanitized metadata such as endpoint path, status code, and a correlation identifier. Add a regression test or static check preventing sensitive request-body logging.

### A-06 — Backend account-info handler can hide database failures

**Severity: High — false-success account state**

Backend:
- `UsersController.GetAccountInfo()` catches database exceptions without recording a safe diagnostic or returning an error.
- It can continue and return HTTP 200 with empty username/email and `hasPasswordSet=false`.

**Required resolution:** Return an appropriate server error when the account query fails. Log a sanitized server-side diagnostic with a correlation ID; never return SQL details or secrets to the client. The client must distinguish a valid empty field from an unavailable account-info response.

### A-07 — Backend login error responses expose exception details

**Severity: High — internal information disclosure**

Backend:
- `LoginController.LoginV1()` and `LoginV2()` include `ex.Message` in the response's `detail` field for database/session exceptions.

**Required resolution:** Return a generic error response and correlation ID. Keep exception details in access-controlled server logs. Do not send database, infrastructure, or session implementation details to clients.

### A-08 — API success flow uses the expected user ID field, but follow-up data is incomplete

**Severity: Medium — account state is only partially populated**

- Backend login returns `userId`; Android's API login parser accepts `userId`.
- Android then asynchronously calls `/users/account-info` and `/my/balance`.
- The balance endpoint returns legacy `robux` and `tickets`, which Android parses. These fields must not be renamed to Studs until the economy migration is designed and implemented end-to-end.
- The current login controller creates a session and emits a cookie, but deployment-level cookie delivery and subsequent authenticated requests have not been verified.

## Request/response compatibility matrix

| Operation | Client contract | Backend source contract | Result |
|---|---|---|---|
| Login | URL-encoded username/password; expects 200 with `userId` | Form parsing supported; returns `userId` | Basic success shape compatible |
| Invalid credentials | Reads top-level `message` on 403 | Returns nested `errors[0].message` | Mismatch |
| Account info | `AgeBracket`, `Email.Value` | `username`, `hasPasswordSet`, string `email` | Mismatch |
| Balance | Reads `robux`, `tickets` | Returns `robux`, `tickets` | Shape compatible; legacy economy |
| Logout | POST `/sign-out/v1`; relies on shared WebView cookie jar | Expires `.ROBLOSECURITY` | Route exists; cookie scope/flags need alignment |
| Session check | GET `/users/account-info` with cookie | Requires authenticated user | Route exists; response mismatch remains |

## Safe implementation order

1. Remove credential-bearing POST body logging in Android.
2. Fix backend cookie security and centralize issue/expire options.
3. Define and test the account-info DTO, including an explicit unknown age state.
4. Align login error schema and client parser; keep unsupported captcha/2SV states explicit.
5. Make account-info/database failures return real error statuses.
6. Remove exception details from public login responses.
7. Add automated tests for login success, invalid credentials, missing fields, cookie attributes, logout invalidation, expired/invalid sessions, account-info response parsing, and database failure behavior.
8. Only then run staging integration tests against a verified HTTPS StudWorks host.

## Staging test plan

Use a dedicated staging database and disposable test accounts only. Never use a real user's password or production session token in tests.

- Confirm form POST is parsed and a successful response contains a positive `userId`.
- Confirm invalid credentials return the documented error envelope without revealing whether an account exists.
- Inspect `Set-Cookie`: expected name, exact domain/path, `Secure`, `HttpOnly`, SameSite, and expiry.
- Confirm Android's HTTP stack and WebView share the intended cookie jar on the actual HTTPS host.
- Confirm `GET /users/account-info` succeeds only with a valid session and returns the agreed DTO.
- Confirm logout expires the same cookie scope and the old token is rejected server-side.
- Confirm expired, malformed, and revoked tokens fail closed.
- Confirm no password, cookie, token, or raw credential-bearing body appears in client or server logs.
- Confirm database outages produce a non-200 response and a sanitized client message.

## Files inspected

Client:
- `Android/NativeShell/src/com/roblox/client/RobloxSettings.java`
- `Android/NativeShell/src/com/roblox/client/managers/SessionManager.java`
- `Android/NativeShell/src/com/roblox/client/http/RbxHttpPostRequest.java`
- `Android/NativeShell/src/com/roblox/client/http/HttpAgent.java`
- `Android/NativeShell/src/com/roblox/client/http/HttpResponse.java`

Backend:
- `Api/Controllers/LoginController.cs`
- `Api/Controllers/SignOutController.cs`
- `Api/Controllers/UsersController.cs`
- `Api/Controllers/MyController.cs`

## Scope and limitations

- This is source-level analysis, not a penetration test or live API test.
- The webserver repository is a fork; source presence does not establish production ownership, deployment, DNS, TLS, or database readiness.
- The authentication token service implementation and deployment configuration were not fully audited in this pass.
- No authentication behavior, API URL, backend route, build setting, or signing configuration was changed.
- No pull request was opened.
