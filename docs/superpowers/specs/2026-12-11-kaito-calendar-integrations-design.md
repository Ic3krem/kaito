# Kaito: calendar integrations (Microsoft 365, Google)

Date: 2026-12-11. Status: draft for owner approval. Separate from v2 AI; can ship before it.

## Intent

Kaito's calendar is local-only plus ICS links. The owner wants their real calendars in the notch (next meeting
countdown, week view). The sign-in code already exists in core (Graph + Google providers, OAuth PKCE loopback on
127.0.0.1, Credential Manager storage, `calendar.signIn/signOut/accounts`), switched off because `ClientIds.cs` is
empty and the menu shows "Coming later".

## Goals

- Sign in with Microsoft (work/school and personal) and Google from Calendar → Accounts. Read-only.
- Events from all accounts merged in the island and week view, with the source shown; per-calendar show/hide.
- Status per account (ok / syncing / sign-in needed / error) and Sign out.

## Non-goals

- Creating or editing events in Outlook/Google (Kaito's own local events stay as they are).
- Shared/delegated mailboxes, room calendars.

## Constraints

- Public client ids live in the public repo (desktop apps cannot keep secrets; Google documents its installed-app
  secret as not confidential).
- Microsoft: an Entra app registration, multi-tenant + personal accounts, public client, redirect
  `http://127.0.0.1`, delegated `Calendars.Read offline_access openid profile`. Free.
- Google: a "Desktop app" OAuth client, scope `calendar.readonly` (a sensitive scope). Unverified apps work for up
  to 100 test users with a warning screen; public use needs Google's verification (free, needs a privacy policy
  page and a short demo video).

## Approach

One sensible way: turn on the existing providers. Fill `ClientIds.cs`, replace the "Coming later" rows with real
Sign in buttons, add per-calendar visibility, and add a privacy policy page (README section or GitHub Pages) for
Google verification. Building new providers would redo working, tested code.

## Owner actions needed

- Choose the account that owns the registrations (Ic3krem personal is the natural fit for a public app).
- Create the Entra app and the Google OAuth client (step-by-step list goes in the plan), then paste the two ids.
- Later, if the app is shared publicly: submit Google verification.

## Left to the builder

- Refresh interval and backoff (existing CalendarService defaults are fine to keep).
- Layout of the per-calendar toggles.
