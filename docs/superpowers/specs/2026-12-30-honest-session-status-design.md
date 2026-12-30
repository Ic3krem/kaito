# Honest session status (step 1 of 4)

**Why:** a "done" badge is only the agent's claim. A session can look finished while a tool call or command still runs.

**What:** with AI on, Kaito lists the Claude Code and Codex sessions on this computer, also those from a terminal, and says what it saw itself.

| State | When |
|---|---|
| working | busy, or the agent stopped talking while a background command still runs |
| quiet | the same tool call has had no result for 10 minutes |
| waiting | the session asks for an answer or permission |
| done | the turn ended with no open tool call; always shown as "Says done" plus file edits and test runs seen |
| stopped | interrupted, or closed before it finished |

**Alerts:** a toast with Open (Agents page) and a two-note sound: "done" (880, 659 Hz) after turns of 30 s or more, "needs you" (660, 880 Hz) for waiting and quiet. Once per change, never for the first list. Silent in focus time, over full-screen apps, and with Settings > Sounds off.

**Approaches:** (a) run `claude agents --json` every few seconds: documented, but starts a whole Claude each time and does not show tool calls; (b) hooks in the user's Claude settings: exact, but changes the user's files; (c) read the session files: cheap and read-only, the format may change. Chosen: (c). Unknown records are skipped, never guessed.

**Limits:** read-only. Only names, states and counts leave the reader; nothing goes to the workflow API or the internet. Edits made through shell commands are not counted. Codex has no process list, so its sessions show for one hour after their last record.

**Not now:** stopping or answering sessions, bringing their terminal to the front.
**Next steps:** one window with the chat inside, agent task board, starter skills.
