# Kaito Calendar Integrations Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Turn on Microsoft 365 and Google calendar sign-in (read-only) with per-calendar show/hide.

**Architecture:** The providers, OAuth PKCE loopback and Credential Manager storage already exist in `core/src/Kaito.Core/Calendar/` and are dormant only because `ClientIds.cs` is empty. This plan adds calendar listing + visibility in core, real Sign in rows in the menu, and the owner's app registrations.

**Tech Stack:** .NET 10 (core, xUnit), Rust + Slint (menu), Microsoft Graph v1.0, Google Calendar API v3.

**Spec:** `docs/superpowers/specs/2026-12-11-kaito-calendar-integrations-design.md`

## Global Constraints

- Read-only scopes: Microsoft `Calendars.Read offline_access openid profile`; Google `https://www.googleapis.com/auth/calendar.readonly`.
- Redirect `http://127.0.0.1` (loopback, any port), never `localhost`.
- Client ids are public and live in the public repo; nothing else secret is committed. Tokens only in Credential Manager (`Kaito/<provider>/<account>`).
- No event create/edit in Outlook/Google. Shared/room calendars out of scope.
- Windows 10 1809+ / 11 x64.

## Review Focus

- Account with many calendars (birthdays, holidays, shared): only the default calendar is shown until the user ticks others; holidays never flood the island.
- Token revoked or password changed: account shows "Sign-in needed", other accounts keep working, no crash loop.
- Same event in two ticked calendars (invites copied): island shows it once (dedupe by provider event id + start).
- Sign-in browser closed without finishing: the menu row returns to "Sign in" within the loopback timeout, no stuck "Signing in…".
- Offline at start: cached events still show, status "error" not "sign-in needed".

---

### Task 1: List calendars and remember which are shown

**Files:**
- Modify: `core/src/Kaito.Core/Calendar/ICalendarProvider.cs`, `GraphProvider.cs`, `GoogleProvider.cs`, `CalendarService.cs`
- Modify: `core/src/Kaito.Core/Protocol/CoreServer.cs` (two new cases)
- Test: `core/tests/Kaito.Core.Tests/CalendarTests.cs`, `CoreServerTests.cs`

**Interfaces:**
- Produces: `record CalendarInfo(string Id, string Name, bool IsDefault)`; `ICalendarProvider.ListCalendarsAsync(CancellationToken) -> Task<IReadOnlyList<CalendarInfo>>`; `FetchAsync` gains `IReadOnlyCollection<string> calendarIds`.
- Produces protocol: `calendar.calendars {provider, account}` → `{calendars:[{id,name,isDefault,shown}]}`; `calendar.setShown {provider, account, calendarId, shown}` → ok, then `calendar.changed`.
- Storage: shown ids per account in `calendar.json` under `shown["<provider>/<account>"]`; missing key = default calendar only.

- [ ] **Step 1: Failing tests**: `ListCalendars_graph_parses_me_calendars` (fixture JSON with `isDefaultCalendar`), `ListCalendars_google_parses_calendarList` (`primary: true` = default), `Fetch_uses_only_shown_calendars` (fake HTTP records URLs: Graph `/me/calendars/{id}/calendarView`, Google `/calendars/{id}/events`), `Unset_shown_means_default_only`, `Duplicate_event_in_two_calendars_shown_once`, `SetShown_persists_and_broadcasts_calendar_changed`.
- [ ] **Step 2: Run** `dotnet test core/Kaito.sln --filter Calendar` → the new tests FAIL.
- [ ] **Step 3: Implement** listing (Graph `GET /me/calendars?$select=id,name,isDefaultCalendar`; Google `GET /users/me/calendarList?fields=items(id,summary,primary)`), per-calendar fetch, dedupe by `(Provider, Id, Start)`, `shown` storage, the two protocol cases.
- [ ] **Step 4: Run** `dotnet test core/Kaito.sln` → all pass.
- [ ] **Step 5: Commit** `feat(core): list calendars per account and fetch only the shown ones`

### Task 2: Client ids and registration guide (owner action gate)

**Files:**
- Modify: `core/src/Kaito.Core/Calendar/ClientIds.cs`
- Create: `docs/calendar-setup.md` (how a fork registers its own ids), `docs/privacy.md` (what Kaito reads, where it is stored, nothing leaves the PC except calls to Microsoft/Google, how to revoke)

- [ ] **Step 1:** Write `docs/calendar-setup.md`: Entra (portal.azure.com → App registrations → New; "Accounts in any organizational directory and personal Microsoft accounts"; platform "Mobile and desktop applications", redirect `http://127.0.0.1`; Allow public client flows = Yes; API permissions Graph delegated `Calendars.Read`, `offline_access`, `openid`, `profile`) and Google (console.cloud.google.com → new project → enable Google Calendar API → OAuth consent screen External, scope `calendar.readonly`, test users → Credentials → OAuth client "Desktop app").
- [ ] **Step 2: STOP and ask the owner** to create both under the Ic3krem account and paste: Microsoft client id, Google client id, Google installed-app secret. Do not continue without them.
- [ ] **Step 3:** Fill `ClientIds.cs`. Run `dotnet test core/Kaito.sln` → `calendar.accounts` test now expects `ready.microsoft = ready.google = true` (update that assertion).
- [ ] **Step 4: Commit** `feat(core): Microsoft and Google calendar client ids; setup + privacy docs`

### Task 3: Menu: real sign-in and calendar toggles

**Files:**
- Modify: `kaito-notch/ui/menu/settings.slint:34-35` (replace "Coming later" rows), `kaito-notch/ui/menu/calendar.slint` (Accounts section), `kaito-notch/src/menu/ui.rs`, `kaito-notch/src/menu/mod.rs`
- Test: `kaito-notch/src/menu/mod.rs` unit tests, `kaito-notch/tests/menu_shot.rs`

**Interfaces:**
- Consumes: `calendar.accounts`, `calendar.signIn`, `calendar.signOut`, `calendar.calendars`, `calendar.setShown` (Task 1).
- Produces: `menu::account_rows(accounts: &Value, ready: &Value) -> Vec<AccountRow>` with `AccountRow { provider, account, label, status: RowStatus }`, `enum RowStatus { SignIn, SigningIn, Ok, SyncNeeded, Error, NotSetUp }`.

- [ ] **Step 1: Failing tests**: `account_rows_show_sign_in_when_ready_and_no_account`, `account_rows_not_set_up_when_ready_false`, `account_rows_map_status_signin_needed_to_sync_needed`, `signing_in_reverts_after_error_reply`.
- [ ] **Step 2: Run** `cargo test --manifest-path kaito-notch/Cargo.toml account_rows` → FAIL.
- [ ] **Step 3: Implement** rows: "Sign in with Microsoft" / "Sign in with Google" buttons, per account a status chip, Sign out, and an expandable list of calendars with switches (`calendar.setShown`). Settings rows point to the Calendar page.
- [ ] **Step 4: Run** unit tests → pass; `cargo test --test menu_shot -- --ignored` → inspect `out/shots/menu-calendar.png`.
- [ ] **Step 5: Commit** `feat(menu): Microsoft and Google sign-in with per-calendar switches`

### Task 4: Live check

- [ ] **Step 1:** Build release core + notch, start with `tools/start-kaito.ps1`. Sign in with one Microsoft and one Google account the owner chooses; tick a second calendar; confirm the island's next meeting and the week view, then Sign out and confirm the events disappear and the Credential Manager entry is gone (`cmdkey /list | findstr Kaito/`).
- [ ] **Step 2:** Record results in `docs/superpowers/notes/2026-12-xx-calendar-live.md`; commit; open PR into `main` (Ic3krem).
