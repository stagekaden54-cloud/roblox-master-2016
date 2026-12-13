# STUDWORKS — Master Platform & Engine Blueprint

> Source: adapted from [studworks-platform](https://github.com/stagekaden54-cloud/studworks-platform) README for use alongside the Studworks Rust engine worktree. This document is policy and architecture guidance only — not runtime code.

# STUDWORKS — Master Platform & Engine Blueprint (`STUDWORKS_BLUEPRINT.md`)

> **Core Mission:** Build an independently developed, privacy-conscious multiplayer 3D sandbox platform and creation engine inspired by the colorful, block-based game aesthetic of the mid-2010s. Studworks is designed as a free-to-play platform with optional purchases, original technology and assets, broad device support, creator tools, and server-authoritative security.

---

## 1. Brand Identity & Ecosystem Naming
* **Platform & Player Client:** **Studworks** (`studworks.com` / `playstudworks.com`)
* **Creation Engine:** **Studworks Studio**
* **Virtual Currency:** **Studs** (optional purchases; platform is 100% free forever)
* **Custom Desktop URI Schemes:**
  * Player Client: `studworks://launch?ticket=<ONE_TIME_REDIS_TOKEN>`
  * Studio Editor: ``studworks-studio://open?placeId=<PLACE_ID>``
* **Linux Flatpak App IDs:** `com.studworks.Player` & `com.studworks.Studio`
* **Clean-Room Legal Rule:** Zero leaked code, zero ripped textures/meshes/sounds, and zero trademarked terms (`Roblox`, `Blox`, `Robux`) anywhere in code, branding, or app store descriptions.

---

## 2. Target Platforms & Launch Waves
* **Wave 1 — Desktop & Web (Zero Store Gatekeepers):**
  * **Windows PC:** Direct `.exe` installers (`StudworksPlayer.exe` & `StudworksStudio.exe`) hosted on Cloudflare R2; zero Steam 30% cut.
  * **Linux & Steam Deck:** Native Vulkan builds distributed via **Flathub** and direct `.AppImage`.
  * **macOS:** Universal `.dmg` binary (Apple Silicon M1–M5+ & Intel) notarized via Apple Developer Program.
  * **Web Portal:** `studworks.com` with smart OS-detection `/download` page (redirects mobile users directly to official App Store / Google Play listings).
* **Wave 2 — Mobile App Stores:**
  * **iOS (iPhone & iPad):** Apple App Store (enforced with **Apple App Attest**).
  * **Android:** Google Play Store (enforced with **Google Play Integrity API**).
* **Wave 3 — Current-Gen Consoles Only (Post-LLC & Live Traction):**
  * **Xbox Series X/S** (via **ID@Xbox**) & **PlayStation 5** (via **PlayStation Partners**).
  * *Intentionally Excluded from the initial platform scope:* Last-gen consoles (PS4, Xbox One) and Nintendo Switch / Switch 2. VR is not an initial launch commitment; a future VR client may be evaluated separately after performance, comfort, accessibility, and platform requirements are validated.

---

## 3. Proprietary Studworks Engine & Client Architecture

* **Engine Ownership:** Studworks will develop and own its own engine, primarily in **Rust**. The Studworks Engine is the planned runtime, renderer, scene/world system, asset pipeline, scripting integration, and platform abstraction layer. External libraries may be evaluated as replaceable components; they do not replace the Studworks Engine or define the platform's identity.
* **Shared Engine Core:** Common systems include the scene graph/world model, entity and component systems, resource and asset management, animation, audio, input, physics integration, networking, UI framework, scripting bridge, profiling, and diagnostics.
* **Rendering Architecture:** All engine systems call a Studworks-owned **Renderer API**. The API separates engine-facing rendering concepts from platform-specific graphics implementations:
  * **PC:** Evaluate Rust-native **wgpu** or a C/C++ renderer such as **bgfx** as candidate backends. Treat these as replaceable implementation choices, not as the Studworks Engine itself.
  * **Xbox Series X|S:** Implement a platform backend using Microsoft's authorized Xbox development environment and graphics interfaces after approval and access to the relevant GDK.
  * **PlayStation 5:** Implement a platform backend using Sony's authorized PlayStation development environment and graphics interfaces after PlayStation Partners approval and access to the relevant SDK.
  * **Important platform boundary:** Public support for Vulkan, Direct3D, or Metal does not prove that a library supports PS5 or Xbox Series X|S. Do not claim console compatibility until it has been verified with the official SDKs and platform-holder requirements.
* **Rust Interoperability:** Prefer Rust for engine systems. Where a selected graphics backend is not Rust-native, isolate its C/C++ interface behind a narrow, audited FFI layer. Keep platform SDK code in private platform-specific modules and do not expose proprietary SDK headers or binaries in public source distributions.
* **Scene & Content Model:** Define a native Studworks scene format and asset pipeline. Importers may be added for documented, user-authorized interchange formats, but imported scripts must never execute automatically and imported content must pass validation before use.
* **Creator Scripting:** Embed the open-source **Luau** runtime through a carefully maintained Rust integration. Define Studworks-owned scripting APIs and capability boundaries. Keep compilation and publishing responsibilities explicit; bytecode encryption or opcode variation may raise reverse-engineering costs but must never be treated as a security boundary.
* **Physics:** Evaluate Jolt and Rapier against the engine's deterministic, networking, platform, and licensing requirements. Use client prediction for responsiveness and server reconciliation for authoritative outcomes; do not assume that every client-side simulation result is trustworthy.
* **Character Systems:** Support an original six-part **Studworks Classic** rig and a more articulated **Studworks Advanced** rig. Keep rig definitions, joint layouts, animation retargeting, hitboxes, and creator-facing APIs documented as Studworks formats rather than copying proprietary assets or source code.
* **Console UI:** Build a shared Rust UI framework with controller-first focus navigation, TV-safe layouts, dynamic button glyphs, accessibility options, and platform-specific integration adapters. Do not depend on Studworks Engine scenes or Studworks Engine-specific UI files.
* **Performance Targets:** Treat 60 FPS as a general desktop/console target and higher refresh rates, including 120 FPS, as optional targets where the device, display, workload, and platform rules allow them. Offer Low, Medium, High, Ultra, and Max quality presets, plus supported per-setting controls. Resolution and frame rate are measured outcomes—not guarantees. Use profiling, frame-time budgets, dynamic resolution where permitted, and platform-specific quality profiles.

## 4. Studworks Studio (Creator Tools & Opt-In AI)
* **Classic 2016 Workspace Layout:** Clean top ribbon bar (Select, Move, Scale, Rotate, Material, Color, Anchor, Lock, Play Solo/Server) + dockable Explorer, Properties, Toolbox, and Output panels.
* **Built-In Action-Game Tools:**
  * **`HitboxService`:** Frame-accurate server-validated spatial hitboxes (eliminating client hit-detection exploits).
  * **R6 Keyframe Animation Editor & VFX Sequencer:** Smooth combo animations, camera shakes, hit-stop frames, and particle trails.
  * **Voxels / Part Destruction API:** Native fracturing and timed map regeneration for destructible arenas.
* **Strictly Opt-In Studio AI (Off by Default):**
  * First-launch prompt asks creators to choose **Classic Mode (AI Off by Default)** or **Assisted Mode (Luau Code Helper & Stud Blockout Generator)**.
  * Zero training on creator scripts/games, sends only selected snippet context, and supports local offline **Ollama / llama.cpp** endpoints.

---

## 5. Defense-in-Depth Anti-Cheat & Client Security Plan

> **Security policy:** Studworks will not claim to be cheat-proof or promise that cheating is mathematically impossible. The objective is to prevent client authority over valuable game outcomes, reduce information leaks, detect abuse proportionately, protect player privacy, and provide meaningful appeals.

### Layer 1 — Server-Authoritative Gameplay

* The server is authoritative for health, damage, hit validation, inventory, currency, purchases, progression, cooldowns, rewards, and persistent player data.
* Clients send bounded player inputs and action requests—not final positions, damage values, rewards, or wallet changes.
* Use client-side prediction for responsive movement, followed by server validation and reconciliation. Validate movement against the current game mode, physics state, latency allowance, and legitimate abilities; unusual states should be investigated rather than automatically treated as proof of cheating.
* Validate every remote action for schema, ownership, state, rate, permissions, and replay resistance. Apply per-account, per-session, and per-action rate limits.
* Choose and document a single transport strategy per use case. Do not describe `quinn`/QUIC and `renet` as interchangeable: QUIC provides encrypted transport semantics, while a custom UDP-based protocol requires its own carefully reviewed authentication, encryption, replay protection, congestion handling, and reliability design.

### Layer 2 — Information Minimization & Anti-ESP

* Replicate only information a client needs for its current game state. Use spatial partitioning, relevance rules, and visibility/occlusion policy to avoid sending hidden opponent state unnecessarily.
* Account for legitimate game mechanics such as radar, spectators, audio cues, team vision, and abilities. Treat these as explicit, server-authorized disclosure rules.
* Audit secondary channels—including replicated objects, metadata, effects, event payloads, and cached state—for accidental disclosure.
* Interest management reduces information available to unauthorized clients; it cannot prevent inspection of information that must be rendered locally.

### Layer 3 — Abuse Detection & Risk Review

* Combine server-side rule violations, repeated impossible state transitions, action-rate anomalies, match context, and longer-term behavioral signals. Use multiple observations and compare against device type, input method, latency, accessibility settings, and game-specific mechanics.
* A statistical anomaly is a signal for review, not automatic proof. Avoid permanent bans based solely on aim smoothness, click timing, a single match, or a single automated score.
* Separate gameplay telemetry from identity and payment data. Restrict access by role, document retention periods, protect logs, and provide an appeal path.
* Use delayed enforcement only where it materially improves detection and does not expose legitimate players to prolonged harm. Publish clear enforcement categories and review procedures.

### Layer 4 — Client Integrity & Platform Security

* Sign release builds, protect signing keys, maintain reproducible build records where practical, verify update integrity, and use secure distribution channels.
* Use platform-supported integrity signals where available (for example, Apple App Attest on supported Apple platforms and Google Play Integrity on supported Android distribution). Treat these as risk signals, not guarantees that every modified client or emulator is blocked.
* Desktop and console integrity capabilities differ. Do not assume mobile attestation, Windows process-mitigation policies, or anti-debugging checks transfer to consoles or provide kernel-level protection.
* Minimize invasive client inspection. Studworks anti-cheat must not scan personal files, browser history, unrelated processes, or collect unrelated device data. Do not rely on obfuscation, anti-debugging, memory hashes, or client secrecy to protect server-owned game rules.
* Keep platform-specific protections optional and compatible with accessibility tools, overlays, capture/streaming software, and legitimate system features. Document any restrictions and test them before release.

### Layer 5 — Enforcement, Appeals & Operational Response

* Use a proportionate ladder: server correction or action rejection for invalid state; temporary match removal or account restrictions for corroborated abuse; escalating suspensions for repeated confirmed violations; permanent termination for severe or repeated misconduct under published rules.
* Do not issue hardware bans automatically. Device-level restrictions create shared-device and resale risks and require a narrow policy, evidence review, expiration/reversal controls, and an appeal process.
* Provide players with a clear notice category, duration, and appeal route without revealing sensitive detection methods that would undermine security.
* Maintain incident response procedures for compromised accounts, leaked credentials, payment abuse, vulnerable clients, and server-side exploits. Rotate secrets, revoke compromised sessions, preserve only necessary evidence, and communicate material incidents appropriately.

### Security Engineering Rules

* Threat-model each major system before launch: client, server, Studio plugins/assets, account sessions, creator uploads, economy, moderation tools, build pipeline, and staff access.
* Use least privilege, short-lived scoped credentials, secrets management, dependency/license review, code review, automated tests, fuzzing of parsers and network message handling, and independent security assessments before public scale.
* Server authority, information minimization, secure operations, and fair enforcement are the core controls. Client hardening is supplementary—not the foundation of anti-cheat.

## 6. Website, Backend & Infrastructure Stack
* **Frontend (`Next.js` + `TypeScript` + `Tailwind CSS`):**
  * Clean-room 2016 portal: Royal Blue (`#0074BD`) fixed topbar, collapsible left navigation drawer, Cool Light Gray (`#E3E5E8`) background, sharp white cards, and Emerald Green (`#00B06F`) action buttons + Classic Light/Dark theme toggle.
  * Pages: **Home**, **Games Catalog**, **Game Details & Live Servers**, **2D R6 Avatar Customizer**, **User Profile & Badges**, **Studs Store**, **Develop & DevEx Portal**, **Parent Portal**, and **Smart `/download` Page**.
* **Backend API (`Rust` + `Axum` + `SQLx`):**
  * Password hashing with **`Argon2id`**, `HttpOnly; Secure; SameSite=Strict` cookies, parameterized SQL queries (zero SQL injection), and `tower-governor` rate limiting.
  * **Session-Locked `DataStoreService`:** Locks player save rows in PostgreSQL to the active game server UUID to prevent item duplication glitches and save wipes.
  * **Global `MessagingService` & Remote Feature Flags:** Powered by Redis Pub/Sub and live config endpoints.
* **Secondary Platform Services (ASP.NET Core):**
  * **ASP.NET Core** runs alongside the existing Rust/Axum backend as a separate service; it does not replace Axum or duplicate the core platform API.
  * **Service Ownership:** ASP.NET Core is intended for designated secondary services such as staff administration, moderation review, internal support tools, operational dashboards, and selected creator-management workflows.
  * **Core Authority Remains in Axum:** Axum remains the authoritative owner of accounts and sessions, core player-facing APIs, game-session coordination, launch tickets, player DataStore operations, platform messaging, wallet mutations, and payment transaction processing.
  * **Identity & Authorization:** ASP.NET Core uses the platform's established identity authority and shared role/permission definitions. It must not introduce a separate user identity system or independently authoritative staff-role records.
  * **Service-to-Service Communication:** Calls between ASP.NET Core and Axum use authenticated internal APIs with narrowly scoped permissions. ASP.NET Core requests core operations through Axum rather than bypassing its business rules.
  * **Database Ownership & Consistency:** Both services may use PostgreSQL where appropriate, but each business capability has one authoritative owner. Avoid competing writes to the same business records; use explicit APIs or documented contracts for cross-service operations.
  * **Wallet & Payments Boundary:** Axum remains the sole authority for Studs wallet credits/debits, purchase fulfillment, Paddle webhook verification, transaction deduplication, and receipt-processing decisions. ASP.NET Core must never independently credit or debit the wallet.
  * **Deployment & Operations:** ASP.NET Core is deployed and monitored as an independent service with its own configuration, health checks, logging, and release pipeline. Add it incrementally when a concrete secondary-service requirement exists; do not split the backend into services solely for technology variety.
* **Database, Cache & Hosting:**
  * **PostgreSQL 17:** Users, encrypted/nullable emails, COPPA parent tokens, dual-ledger wallets (`purchased_studs` vs. `creator_earned_studs`), badges, tenure levels, and DataStores.
  * **Redis / Valkey:** 60-second single-use `studworks://` launch tickets, live server player counts, and waiting queues.
  * **Cloudflare + Caddy + Linux VPS/Bare-Metal:** Cloudflare DNS/WAF/DDoS proxy hiding origin server IPs + **Cloudflare R2** CDN for `.exe` installers, R6 avatar renders, and game assets.

---

## 7. Community Features, Badges & Moderation
* **Classic Platform Badges & Loyalty Tenure:**
  * **Combat & Social Badges:** *Friend*, *Initiate* (10 KOs), *Warrior* (100 KOs), *Studmaster* (250 KOs), *Administrator*.
  * **"Server Melter" Award:** Special badge & profile trophy awarded to creators whose game updates push server concurrency to record highs.
  * **Non-Tradable Account Tenure Tiers:** *Newcomer*, *Regular* (3 mo), *Veteran* (1 yr), *Pioneer* (2 yr), *Founding Legend* (5 yr).
* **Fix-First Creator Moderation:**
  * Automated safety and rights-management tools may flag potentially disallowed textures, audio, or other uploads for review. Automated matches are signals for trained review, not final legal findings or the sole basis for severe enforcement.
  * Where appropriate, moderators may temporarily restrict or unlist specific content while reviewing a report, identify the affected asset to the creator when safe and appropriate, and provide a correction or appeal path. Serious safety incidents require a separate protective response.
* **Staff Maturity Verification (Zero ID / Face Scans):**
  * **16+ Limited Community Helpers:** Any youth participation must be lawful, voluntary, appropriately supervised, narrowly permissioned, and reviewed by qualified adults. Helpers under 18 must not independently handle sensitive child-safety reports, payment disputes, legal notices, or private user data.
  * **18+ Moderation and Trust & Safety Roles:** Adults supervise users and handle sensitive reports, escalations, and enforcement. Staff screening and age-assurance methods must be proportionate, privacy-conscious, and reviewed for legal compliance; payment onboarding is not an age-verification substitute.

---

## 8. Privacy, Child Safety (COPPA) & Legal Policies
* **Data-Minimizing Verification Goal:** Prefer privacy-preserving age and parent-verification methods, but do not promise that no ID-based verification will ever be required in every jurisdiction or by every platform. Any verification design requires legal review and clear data-retention limits.
* **Zero Ad Trackers & Minimal Data (Policy Goal):** No third-party behavioral-advertising trackers and no sale of personal data. Collect only data needed to operate, secure, and support the service; define retention periods and access controls.

> Full privacy, COPPA, voice, age-assurance, economy, and community policy sections continue in the upstream [studworks-platform](https://github.com/stagekaden54-cloud/studworks-platform) README. Keep this engine tree aligned with that document; prefer the platform repo as the canonical source when the two diverge.

---

## Engine worktree notes (local)

* Current Rust crates live under `crates/` (`engine-core`, `player-system`, `net-proto`, `desktop-client`).
* `net-proto` is a clean-room session protocol (not wire-compatible with 2016 RakNet).
* Desktop client assets under `content/` used for early rendering smoke tests must not be treated as Studworks shipping content until replaced with original or licensed materials (see Clean-Room Legal Rule above).
